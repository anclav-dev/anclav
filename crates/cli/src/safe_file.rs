//! Race-free regular-file open helper: avoids TOCTOU symlink swaps and FIFO
//! open hangs by opening with `O_NOFOLLOW | O_NONBLOCK` on Unix and checking
//! the opened file descriptor's metadata.

use std::fs::{File, OpenOptions};
use std::path::Path;

use anyhow::{Context, Result, bail};

/// Opens `path` read-only without following symlinks and without blocking on
/// FIFOs/named pipes, then verifies the opened descriptor is a regular file.
/// Returns `(file, file_len)`.
pub fn open_regular_file_nofollow(path: &Path, action: &str) -> Result<(File, u64)> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = match opts.open(path) {
        Ok(f) => f,
        #[cfg(unix)]
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
            bail!("refusing to {action} from symlink {}", path.display());
        }
        Err(e) => return Err(e).with_context(|| format!("open {}", path.display())),
    };
    let meta = file
        .metadata()
        .with_context(|| format!("inspect {}", path.display()))?;
    if !meta.file_type().is_file() {
        bail!("refusing to {action} from non-regular file {}", path.display());
    }
    Ok((file, meta.len()))
}
