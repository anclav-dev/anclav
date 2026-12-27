//! Safe wrapper over the libkrun C API. The only module of the project with `unsafe`.
//!
//! Each call checks libkrun's return code; strings cross as owned `CString`s that live
//! until the call returns (libkrun copies what it keeps).
#![allow(unsafe_code)]

use std::ffi::{CString, c_char};
#[cfg(target_os = "macos")]
use std::os::fd::FromRawFd;
use std::os::fd::{IntoRawFd, OwnedFd};
use std::path::Path;

use anclav_vmm_protocol::KRUN_LOG_ENV;
use anyhow::{Context, Result, anyhow, bail};

mod sys {
    use std::ffi::c_char;
    #[link(name = "krun")]
    unsafe extern "C" {
        pub fn krun_set_log_level(level: u32) -> i32;
        pub fn krun_create_ctx() -> i32;
        pub fn krun_set_vm_config(ctx: u32, vcpus: u8, ram_mib: u32) -> i32;
        pub fn krun_set_kernel(
            ctx: u32,
            path: *const c_char,
            format: u32,
            initramfs: *const c_char,
            cmdline: *const c_char,
        ) -> i32;
        pub fn krun_add_disk2(ctx: u32, id: *const c_char, path: *const c_char, format: u32, ro: bool)
        -> i32;
        pub fn krun_disable_implicit_vsock(ctx: u32) -> i32;
        pub fn krun_add_vsock(ctx: u32, tsi_features: u32) -> i32;
        pub fn krun_add_vsock_port2(ctx: u32, port: u32, path: *const c_char, listen: bool) -> i32;
        pub fn krun_add_net_unixstream(
            ctx: u32,
            path: *const c_char,
            fd: i32,
            mac: *mut u8,
            features: u32,
            flags: u32,
        ) -> i32;
        pub fn krun_set_console_output(ctx: u32, path: *const c_char) -> i32;
        #[cfg(target_os = "macos")]
        pub fn krun_get_shutdown_eventfd(ctx: u32) -> i32;
        pub fn krun_set_balloon_free_page_reporting_mode(ctx: u32, mode: u32) -> i32;
        pub fn krun_start_enter(ctx: u32) -> i32;
    }
}

const DISK_FORMAT_RAW: u32 = 0;
const KERNEL_FORMAT_RAW: u32 = 0;
const KERNEL_FORMAT_ELF: u32 = 1;
const KERNEL_FORMAT_IMAGE_GZ: u32 = 4;
const KERNEL_FORMAT_IMAGE_ZSTD: u32 = 5;
const FREE_PAGE_REPORTING_REPLACE: u32 = 1;
const NO_TSI: u32 = 0;
const LOG_LEVEL_WARN: u32 = 2;
/// Present only in our patched build (`third_party/libkrun`).
#[cfg(target_arch = "aarch64")]
const SET_CPU_MIDR: &std::ffi::CStr = c"krun_set_cpu_midr";
#[cfg(target_arch = "aarch64")]
const SET_CPU_ID_CAPS: &std::ffi::CStr = c"krun_set_cpu_id_caps";

/// Looks up a function only our patched libkrun exports.
#[cfg(target_arch = "aarch64")]
fn patched_symbol(name: &std::ffi::CStr) -> Result<*mut std::ffi::c_void> {
    // SAFETY: dlsym with a valid NUL-terminated name on the default handle.
    let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    if sym.is_null() {
        bail!(
            "this libkrun lacks {} (unpatched build); refusing to show the host's CPU",
            name.to_string_lossy()
        );
    }
    Ok(sym)
}

#[derive(Debug, Clone, Copy)]
pub enum KernelFormat {
    Raw,
    Elf,
    ImageGz,
    ImageZstd,
}

fn check(what: &str, ret: i32) -> Result<()> {
    if ret < 0 {
        bail!(
            "libkrun {what} failed: {}",
            std::io::Error::from_raw_os_error(-ret)
        );
    }
    Ok(())
}

fn c_path(p: &Path) -> Result<CString> {
    CString::new(p.as_os_str().as_encoded_bytes()).with_context(|| format!("path with NUL: {}", p.display()))
}

/// A libkrun context being configured. `start` consumes the process.
#[derive(Debug)]
pub struct Krun {
    ctx: u32,
}

impl Krun {
    pub fn new() -> Result<Self> {
        // SAFETY: plain integer argument; no pointers.
        let level = std::env::var(KRUN_LOG_ENV)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(LOG_LEVEL_WARN);
        check("set_log_level", unsafe { sys::krun_set_log_level(level) })?;
        // SAFETY: no arguments; returns a context id or a negative errno.
        let ctx = unsafe { sys::krun_create_ctx() };
        check("create_ctx", ctx)?;
        Ok(Self {
            ctx: u32::try_from(ctx)?,
        })
    }

    pub fn vm_config(&self, vcpus: u8, ram_mib: u32) -> Result<()> {
        // SAFETY: plain integer arguments.
        check("set_vm_config", unsafe {
            sys::krun_set_vm_config(self.ctx, vcpus, ram_mib)
        })
    }

    pub fn kernel(
        &self,
        path: &Path,
        format: KernelFormat,
        initrd: Option<&Path>,
        cmdline: &str,
    ) -> Result<()> {
        let path = c_path(path)?;
        let initrd = initrd.map(c_path).transpose()?;
        let cmdline = CString::new(cmdline).context("cmdline with NUL")?;
        let format = match format {
            KernelFormat::Raw => KERNEL_FORMAT_RAW,
            KernelFormat::Elf => KERNEL_FORMAT_ELF,
            KernelFormat::ImageGz => KERNEL_FORMAT_IMAGE_GZ,
            KernelFormat::ImageZstd => KERNEL_FORMAT_IMAGE_ZSTD,
        };
        let initrd_ptr = initrd.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
        // SAFETY: every pointer is a valid NUL-terminated string (or null for initrd) that
        // outlives the call.
        check("set_kernel", unsafe {
            sys::krun_set_kernel(self.ctx, path.as_ptr(), format, initrd_ptr, cmdline.as_ptr())
        })
    }

    pub fn raw_disk(&self, serial: &str, path: &Path, read_only: bool) -> Result<()> {
        let id = CString::new(serial).context("serial with NUL")?;
        let path = c_path(path)?;
        // SAFETY: valid NUL-terminated strings outliving the call.
        check("add_disk2", unsafe {
            sys::krun_add_disk2(self.ctx, id.as_ptr(), path.as_ptr(), DISK_FORMAT_RAW, read_only)
        })
    }

    /// vsock without TSI: the guest gets no implicit route to the host's network.
    pub fn vsock_without_tsi(&self) -> Result<()> {
        // SAFETY: plain integer arguments.
        check("disable_implicit_vsock", unsafe {
            sys::krun_disable_implicit_vsock(self.ctx)
        })?;
        // SAFETY: plain integer arguments.
        check("add_vsock", unsafe { sys::krun_add_vsock(self.ctx, NO_TSI) })
    }

    /// `listen = false`: the guest connects out and libkrun connects to `path`.
    /// `listen = true`: libkrun listens on `path` and connects into the guest.
    pub fn vsock_port(&self, port: u32, path: &Path, listen: bool) -> Result<()> {
        let path = c_path(path)?;
        // SAFETY: valid NUL-terminated string outliving the call.
        check("add_vsock_port2", unsafe {
            sys::krun_add_vsock_port2(self.ctx, port, path.as_ptr(), listen)
        })
    }

    /// A NIC backed by a stream socket (frames with a 4-byte length); libkrun owns `fd`
    /// from here on. No offloads: frames stay Ethernet-sized with real checksums.
    pub fn nic(&self, fd: OwnedFd, mac: [u8; 6]) -> Result<()> {
        let mut mac = mac;
        let fd = fd.into_raw_fd();
        // SAFETY: the MAC buffer is 6 bytes as libkrun expects; ownership of `fd` passes
        // to libkrun.
        check("add_net_unixstream", unsafe {
            sys::krun_add_net_unixstream(self.ctx, std::ptr::null(), fd, mac.as_mut_ptr(), 0, 0)
        })
    }

    pub fn console_to(&self, path: &Path) -> Result<()> {
        let path = c_path(path)?;
        // SAFETY: valid NUL-terminated string outliving the call.
        check("set_console_output", unsafe {
            sys::krun_set_console_output(self.ctx, path.as_ptr())
        })
    }

    /// Writing a non-zero u64 to the returned fd asks the guest to power off.
    /// Only provided by libkrun on macOS/aarch64; Linux KVM guests stop via the
    /// guest agent (`GuestRequest::PowerOff`).
    #[cfg_attr(
        not(target_os = "macos"),
        allow(clippy::unused_self, clippy::unnecessary_wraps)
    )]
    pub fn shutdown_fd(&self) -> Result<Option<OwnedFd>> {
        #[cfg(target_os = "macos")]
        {
            // SAFETY: plain integer argument; returns a new fd owned by the caller.
            let fd = unsafe { sys::krun_get_shutdown_eventfd(self.ctx) };
            check("get_shutdown_eventfd", fd)?;
            // SAFETY: libkrun hands us a fresh descriptor that nothing else closes.
            Ok(Some(unsafe { OwnedFd::from_raw_fd(fd) }))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Ok(None)
        }
    }

    /// Memory the guest frees goes back to the host, which keeps warm VMs cheap.
    pub fn return_free_memory(&self) -> Result<()> {
        // SAFETY: plain integer arguments.
        check("set_balloon_free_page_reporting_mode", unsafe {
            sys::krun_set_balloon_free_page_reporting_mode(self.ctx, FREE_PAGE_REPORTING_REPLACE)
        })
    }

    /// Sets the CPU model the guest sees. Fails when libkrun is not our patched build,
    /// so a stock library can never show the host's CPU by accident.
    #[cfg(target_arch = "aarch64")]
    pub fn cpu_midr(&self, midr: u64) -> Result<()> {
        let sym = patched_symbol(SET_CPU_MIDR)?;
        // SAFETY: the symbol has the signature declared in our patched libkrun.h.
        let f: extern "C" fn(u32, u64) -> i32 = unsafe { std::mem::transmute(sym) };
        check("set_cpu_midr", f(self.ctx, midr))
    }

    /// Caps the feature ID registers so the guest lists the model's features.
    #[cfg(target_arch = "aarch64")]
    pub fn cpu_id_caps(&self, caps: &[u64; 6]) -> Result<()> {
        let sym = patched_symbol(SET_CPU_ID_CAPS)?;
        // SAFETY: the symbol has the signature declared in our patched libkrun.h.
        let f: unsafe extern "C" fn(u32, *const u64, usize) -> i32 = unsafe { std::mem::transmute(sym) };
        // SAFETY: the pointer and length describe `caps`, which outlives the call.
        check("set_cpu_id_caps", unsafe {
            f(self.ctx, caps.as_ptr(), caps.len())
        })
    }

    /// Starts the VM. Returns only on a configuration error; otherwise libkrun exits
    /// the process when the guest powers off.
    pub fn start(self) -> anyhow::Error {
        // SAFETY: plain integer argument; the context was fully configured above.
        let ret = unsafe { sys::krun_start_enter(self.ctx) };
        anyhow!(
            "libkrun start_enter failed: {}",
            std::io::Error::from_raw_os_error(-ret)
        )
    }
}

/// Keeps the compiler honest about the pointer type used by `kernel`.
const _: fn() -> *const c_char = std::ptr::null;
