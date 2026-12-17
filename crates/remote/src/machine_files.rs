//! The image files a server's machine boots from (its kernel, initrd, layers
//! and the root its disk is made from), put on the server once each, checked
//! by sha256 (ADR 0019, Phase 4): `<data>/images/<image id>/<file>`, with the
//! sha256 beside it so the next start asks one small question instead of
//! sending gigabytes again.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use anclav_app::{AdapterError, RemoteHost};
use anclav_domain::{RemoteFolder, Server};

use crate::SshRemote;

type Result<T> = std::result::Result<T, AdapterError>;

/// What a file of this computer hashed to, while it is unchanged.
#[derive(Debug, Default)]
pub struct Sums(Mutex<HashMap<PathBuf, (SystemTime, u64, String)>>);

const HASH_CHUNK: usize = 1024 * 1024;
/// A small file read or written on the server, or a folder made there.
const NOTE_LIMIT: Duration = Duration::from_secs(60);

impl Sums {
    fn sha256(&self, path: &Path) -> Result<String> {
        let meta = std::fs::metadata(path)?;
        let key = (meta.modified()?, meta.len());
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((t, n, sum)) = known.get(path)
            && (*t, *n) == key
        {
            return Ok(sum.clone());
        }
        let mut file = std::fs::File::open(path)?;
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = vec![0; HASH_CHUNK];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            ctx.update(&buf[..n]);
        }
        let sum = anclav_domain::hex_encode(ctx.finish().as_ref());
        known.insert(path.to_owned(), (key.0, key.1, sum.clone()));
        Ok(sum)
    }
}

/// Where `local`, a file in one of this computer's images
/// (`…/images/<image id>/<file>`), is on the server.
pub fn on_server(data: &RemoteFolder, local: &Path) -> Result<String> {
    let name = |p: Option<&std::ffi::OsStr>| -> Result<String> {
        let n = p.and_then(|n| n.to_str()).ok_or("not an image's file")?;
        if n.is_empty()
            || n.starts_with('.')
            || !n
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(format!("not a plain name for the server: {n:?}").into());
        }
        Ok(n.to_owned())
    };
    let file = name(local.file_name())?;
    let image = name(local.parent().and_then(Path::file_name))?;
    Ok(format!("{}/images/{image}/{file}", data.as_str()))
}

/// Puts `local` at its place on the server unless the same file is there.
pub fn put(
    remote: &SshRemote,
    sums: &Sums,
    server: &Server,
    data: &RemoteFolder,
    local: &Path,
) -> Result<String> {
    let there = on_server(data, local)?;
    let sum = sums.sha256(local)?;
    let said = remote.exec(server, &format!("cat {there}.sha256"), &[], NOTE_LIMIT)?;
    if String::from_utf8_lossy(&said.stdout).trim() == sum {
        return Ok(there);
    }
    let folder = there.rsplit_once('/').map_or(there.as_str(), |(dir, _)| dir);
    let made = remote.exec(
        server,
        &format!("sh -c 'umask 077 && mkdir -p {folder}'"),
        &[],
        NOTE_LIMIT,
    )?;
    if made.code != Some(0) {
        return Err(format!("make {folder} on the server: {}", made.stderr.trim()).into());
    }
    remote.upload(server, local, &there, &sum, &mut |_| {})?;
    let noted = remote.exec(
        server,
        &format!("sh -c 'cat > {there}.sha256'"),
        sum.as_bytes(),
        NOTE_LIMIT,
    )?;
    if noted.code != Some(0) {
        return Err(format!("note the sha256 of {there}: {}", noted.stderr.trim()).into());
    }
    Ok(there)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_images_file_goes_to_the_same_place_in_the_servers_folder() {
        let data = RemoteFolder::try_from("/home/u/.local/share/anclav").unwrap();
        let local = Path::new("/Users/me/Library/Application Support/Anclav/images/debian-13-x/vmlinuz");
        assert_eq!(
            on_server(&data, local).unwrap(),
            "/home/u/.local/share/anclav/images/debian-13-x/vmlinuz"
        );
        assert!(on_server(&data, Path::new("/x/images/a b/vmlinuz")).is_err());
        assert!(on_server(&data, Path::new("/x/images/i/..")).is_err());
    }
}
