use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anclav_win_bridge::{
    BridgeClient, BridgeError, BridgeHandler, Capabilities, HelloAck, HelloReq, PROTOCOL_VERSION,
    ProjectDirty, RpcError, RpcRequest, StreamKind, StreamStarter, serve,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

use crate::diag::WslReadiness;
use crate::lifecycle::{CommandOutput, EngineManager, HostContext, WslCommandRunner};
use crate::shell::{WinShellState, terminal_ssh_spec, validate_external_url};
use crate::tcp_forward::start_loopback_forward;
use crate::vault_key::{MasterKeyProtector, SealedKeyStore, VaultKeyError};
use crate::watcher::ProjectWatcher;
use crate::ws_bridge::start_view_ws;
use crate::wsl::WslCommandSpec;
use crate::ENGINE_DISTRO;

struct XorProtector;

impl MasterKeyProtector for XorProtector {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plaintext.iter().map(|b| b ^ 0x5A).collect())
    }

    fn unprotect(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        Ok(Zeroizing::new(ciphertext.iter().map(|b| b ^ 0x5A).collect()))
    }
}

#[test]
fn sealed_key_store_creates_loads_and_rejects_corruption() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("vault.key");
    let store = SealedKeyStore::new(path.clone(), XorProtector);

    assert!(store.load().expect("absent").is_none());
    let first = store.load_or_create().expect("create");
    assert_eq!(first.as_bytes().len(), 32);
    let second = store.load_or_create().expect("reload");
    assert_eq!(first, second);

    let on_disk = std::fs::read(&path).expect("read");
    assert!(!on_disk.windows(32).any(|w| w == first.as_bytes()));

    std::fs::write(&path, b"BADMAGIC1234567890").expect("corrupt");
    assert!(matches!(store.load(), Err(VaultKeyError::CorruptedBlob)));

    #[cfg(unix)]
    {
        let target = dir.path().join("target");
        std::fs::create_dir_all(&target).expect("mkdir");
        let link_gp = dir.path().join("gp-link");
        std::os::unix::fs::symlink(&target, &link_gp).expect("symlink gp");
        let gp_store = SealedKeyStore::new(link_gp.join("sub").join("vault.key"), XorProtector);
        assert!(matches!(gp_store.load(), Err(VaultKeyError::SymlinkRejected(_))));

        let link_file = dir.path().join("file-link");
        std::os::unix::fs::symlink(&path, &link_file).expect("symlink file");
        let file_store = SealedKeyStore::new(link_file, XorProtector);
        assert!(matches!(file_store.load(), Err(VaultKeyError::SymlinkRejected(_))));
    }
}

#[test]
fn shell_helpers_validate_urls_and_profile_ids() {
    assert!(validate_external_url("https://anclav.sh/docs").is_ok());
    assert!(validate_external_url("http://127.0.0.1:8080").is_ok());
    assert!(validate_external_url("https://").is_err());
    assert!(validate_external_url("file:///etc/passwd").is_err());
    assert!(validate_external_url("https://a.com\" & calc").is_err());
    assert!(validate_external_url("https://a.com\n").is_err());

    assert!(terminal_ssh_spec("prof_1-ok").is_ok());
    assert!(terminal_ssh_spec("-oProxyCommand=calc").is_err());
    assert!(terminal_ssh_spec("../etc").is_err());
    assert!(terminal_ssh_spec("").is_err());

    let state = WinShellState::new(WslReadiness::WslNotInstalled { host: None });
    assert_eq!(state.readiness(), WslReadiness::WslNotInstalled { host: None });
}

struct FakeRunner {
    wsl_installed: bool,
    distros: Mutex<Vec<String>>,
    probe_out: String,
    imports: Mutex<usize>,
}

impl WslCommandRunner for FakeRunner {
    fn run(&self, spec: &WslCommandSpec) -> io::Result<CommandOutput> {
        let first = spec.args.first().and_then(|s| s.to_str()).unwrap_or("");
        match first {
            "--status" => Ok(CommandOutput {
                success: self.wsl_installed,
                stdout: Vec::new(),
                stderr: Vec::new(),
            }),
            "--list" => {
                let guard = self.distros.lock().expect("lock");
                if guard.is_empty() {
                    // Simulate fresh Windows 11 `wsl --install --no-distribution`:
                    // `wsl --list --quiet` exits non-zero when 0 distros are installed.
                    return Ok(CommandOutput {
                        success: false,
                        stdout: Vec::new(),
                        stderr: b"Windows Subsystem for Linux has no installed distributions.".to_vec(),
                    });
                }
                Ok(CommandOutput {
                    success: true,
                    stdout: guard.join("\r\n").into_bytes(),
                    stderr: Vec::new(),
                })
            }
            "--import" => {
                *self.imports.lock().expect("lock") += 1;
                self.distros
                    .lock()
                    .expect("lock")
                    .push(ENGINE_DISTRO.to_owned());
                Ok(CommandOutput {
                    success: true,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
            }
            "-d" => Ok(CommandOutput {
                success: true,
                stdout: self.probe_out.as_bytes().to_vec(),
                stderr: Vec::new(),
            }),
            _ => Ok(CommandOutput {
                success: false,
                stdout: Vec::new(),
                stderr: b"unexpected".to_vec(),
            }),
        }
    }
}

#[test]
fn engine_manager_handles_fresh_zero_distro_wsl2_and_imports_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let runner = FakeRunner {
        wsl_installed: true,
        distros: Mutex::new(Vec::new()),
        probe_out: "ARCH=x86_64\nKERNEL=6.6.87\nCPU_VIRT=intel-vmx\nKVM=rw\nFUSE=rw\nINTEROP=blocked\nVERSION=0.3.9\n"
            .into(),
        imports: Mutex::new(0),
    };
    let mgr = EngineManager::new(ENGINE_DISTRO, runner).expect("manager");
    let host = HostContext {
        windows_build: 26100,
        host_arch: "AMD64".into(),
        wslconfig_path: None,
        hypervisor_present: Some(true),
        wsl_version: Some("2.3.26.0".into()),
        ..HostContext::default()
    };
    // Fresh WSL2 with 0 distros must report EngineNotImported (not WslNotInstalled).
    assert!(matches!(
        mgr.inspect(&host).expect("inspect"),
        WslReadiness::EngineNotImported { .. }
    ));

    // Pending reboot / hypervisor disabled takes precedence before distro import.
    let pending_reboot = HostContext {
        hypervisor_present: Some(false),
        virtual_machine_platform_enabled: Some(true),
        ..host.clone()
    };
    assert!(matches!(
        mgr.inspect(&pending_reboot).expect("reboot"),
        WslReadiness::RebootRequired { .. }
    ));

    // Legacy inbox WSL triggers WslUpdateRequired.
    let legacy_wsl = HostContext {
        wsl_version: Some("legacy".into()),
        ..host.clone()
    };
    assert!(matches!(
        mgr.inspect(&legacy_wsl).expect("legacy"),
        WslReadiness::WslUpdateRequired {
            current_version: None,
            ..
        }
    ));

    let tar = dir.path().join("rootfs.tar.gz");
    assert!(mgr.ensure_imported(&dir.path().join("eng"), &tar).expect("import"));
    assert!(!mgr.ensure_imported(&dir.path().join("eng"), &tar).expect("idempotent"));
    assert!(matches!(
        mgr.inspect(&host).expect("inspect ready"),
        WslReadiness::Ready { .. }
    ));
}

#[tokio::test]
async fn project_watcher_debounces_burst_edits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (tx, mut rx) = mpsc::channel::<ProjectDirty>(16);
    let watcher = ProjectWatcher::with_debounce(tx, Duration::from_millis(60));
    watcher.watch("p1", "app", dir.path()).expect("watch");
    assert_eq!(watcher.watched_count(), 1);

    for i in 0..5 {
        std::fs::write(dir.path().join(format!("f{i}.txt")), "hello").expect("write");
    }

    let dirty = tokio::time::timeout(Duration::from_secs(3), rx.recv())
        .await
        .expect("timeout")
        .expect("dirty event");
    assert_eq!(dirty.profile_id, "p1");
    assert_eq!(dirty.project, "app");

    assert!(watcher.unwatch("p1", "app"));
    assert_eq!(watcher.watched_count(), 0);
}

struct EchoStreamHandler;

impl BridgeHandler for EchoStreamHandler {
    fn on_hello(&self, _req: HelloReq) -> anclav_win_bridge::BoxFuture<'_, Result<HelloAck, BridgeError>> {
        Box::pin(async {
            Ok(HelloAck {
                protocol: PROTOCOL_VERSION,
                capabilities: Capabilities {
                    kvm_available: true,
                    kvm_reason: None,
                    fuse_available: true,
                    engine_version: "0.3.9".into(),
                    arch: "x86_64".into(),
                },
                vault_sock_ready: true,
            })
        })
    }

    fn on_rpc(
        &self,
        _req: RpcRequest,
    ) -> anclav_win_bridge::BoxFuture<'_, Result<serde_json::Value, RpcError>> {
        Box::pin(async { Ok(serde_json::json!({})) })
    }

    fn on_stream(
        &self,
        _kind: StreamKind,
    ) -> anclav_win_bridge::BoxFuture<'_, Result<StreamStarter, String>> {
        Box::pin(async {
            let starter: StreamStarter = Box::new(|mut s| {
                tokio::spawn(async move {
                    while let Some(chunk) = s.recv().await {
                        if s.send(chunk).await.is_err() {
                            break;
                        }
                    }
                });
            });
            Ok(starter)
        })
    }

    fn on_project_dirty(&self, _dirty: ProjectDirty) -> anclav_win_bridge::BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

#[tokio::test]
async fn loopback_forward_and_view_ws_roundtrip() {
    let (c2s_w, c2s_r) = tokio::io::duplex(64 * 1024);
    let (s2c_w, s2c_r) = tokio::io::duplex(64 * 1024);
    let (_ev_tx, ev_rx) = mpsc::channel(8);
    let server = tokio::spawn(async move { serve(c2s_r, s2c_w, Arc::new(EchoStreamHandler), ev_rx).await });

    let (client, _events) = BridgeClient::connect(
        s2c_r,
        c2s_w,
        HelloReq {
            protocol: PROTOCOL_VERSION,
            host_version: "0.3.9".into(),
            vault_key: None,
        },
    )
    .await
    .expect("connect");
    let client = Arc::new(client);

    // 1. TCP LoopbackForwarder roundtrip
    let fwd = start_loopback_forward(
        Arc::clone(&client),
        StreamKind::PortForward {
            profile_id: "p1".into(),
            guest_port: 8080,
        },
    )
    .await
    .expect("forward");
    let mut tcp = TcpStream::connect(("127.0.0.1", fwd.port()))
        .await
        .expect("connect tcp");
    tcp.write_all(b"ping-port").await.expect("write");
    let mut echoed = [0u8; 9];
    tcp.read_exact(&mut echoed).await.expect("read");
    assert_eq!(&echoed, b"ping-port");
    drop(tcp);
    fwd.close();

    // 2. ViewWsBridge rejects wrong token concurrently (even while a silent prober sits open)
    let view_stream = client
        .open_stream(StreamKind::View {
            profile_id: "p1".into(),
        })
        .await
        .expect("open view");
    let (url, handle) = start_view_ws(view_stream).await.expect("start ws");
    let stripped = url.strip_prefix("ws://127.0.0.1:").expect("ws url");
    let (port_str, token) = stripped.split_once('/').expect("port/token");
    let port: u16 = port_str.parse().expect("port");

    // Silent slowloris prober must not block WebView2's handshake.
    let _silent = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("silent prober");

    let mut bad = TcpStream::connect(("127.0.0.1", port)).await.expect("bad tcp");
    bad.write_all(
        b"GET /wrong HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
    )
    .await
    .expect("write bad");
    let mut resp = vec![0u8; 64];
    let n = bad.read(&mut resp).await.expect("read 403");
    assert!(String::from_utf8_lossy(&resp[..n]).starts_with("HTTP/1.1 403"));
    drop(bad);

    let mut good = TcpStream::connect(("127.0.0.1", port)).await.expect("good tcp");
    let req = format!(
        "GET /{token} HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: binary\r\n\r\n"
    );
    good.write_all(req.as_bytes()).await.expect("write good");
    let mut hdr = vec![0u8; 256];
    let n = good.read(&mut hdr).await.expect("read 101");
    assert!(String::from_utf8_lossy(&hdr[..n]).starts_with("HTTP/1.1 101"));

    let payload = b"RFB";
    let mask = [1u8, 2, 3, 4];
    let mut frame = vec![0x82u8, 0x80 | 3, mask[0], mask[1], mask[2], mask[3]];
    for (i, &b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i & 3]);
    }
    good.write_all(&frame).await.expect("write ws frame");
    let mut reply = [0u8; 5];
    good.read_exact(&mut reply).await.expect("read ws frame");
    assert_eq!(reply[0], 0x82);
    assert_eq!(reply[1], 3);
    assert_eq!(&reply[2..5], b"RFB");

    // 3. WinShellState::close_view & clear_client (disconnect leaves teardown to reconnect loop)
    let shell = WinShellState::new(WslReadiness::Checking);
    shell.set_client(Arc::clone(&client));
    shell.track_view("p1".into(), handle);
    assert_eq!(shell.open_view_count(), 1);
    assert!(shell.close_view("p1"));
    assert!(!shell.close_view("p1"));
    assert_eq!(shell.open_view_count(), 0);
    assert!(shell.client().is_some());
    server.abort();
    let _ = server.await;
    let err = shell
        .daemon_call("ping".into(), serde_json::json!({}), vec![])
        .await
        .expect_err("disconnected");
    assert_eq!(err.code, "engine_disconnected");
    assert!(shell.client().is_some(), "reconnect loop owns client teardown");
    shell.clear_client();
    assert!(shell.client().is_none());
    drop(client);
}
