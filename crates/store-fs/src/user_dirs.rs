//! The person's own folders as their system names them: on Linux the session's
//! language names them (`~/Документы`, `~/Téléchargements`, `~/ドキュメント`), and
//! `xdg-user-dirs` keeps the names in `user-dirs.dirs`. Read so that an agent's
//! project rule ([`anclav_domain::FolderGuard::personal`]) knows them.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The file is a few hundred bytes; a larger one is not read past this.
const MAX_BYTES: u64 = 64 * 1024;

/// The folders `user-dirs.dirs` names for `home` (desktop, documents,
/// downloads, music, pictures, public, templates, videos), each strictly
/// inside or outside `home` (a folder set to `$HOME` itself, meaning "none",
/// is left out). None when there is no such file.
pub fn personal_folders(home: &Path) -> Vec<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    personal_folders_in(&config, home)
}

fn personal_folders_in(config: &Path, home: &Path) -> Vec<PathBuf> {
    let Ok(file) = File::open(config.join("user-dirs.dirs")) else {
        return Vec::new();
    };
    let mut text = String::new();
    if file.take(MAX_BYTES).read_to_string(&mut text).is_err() {
        return Vec::new();
    }
    parse(&text, home)
}

/// The folders in a `user-dirs.dirs` text: `XDG_<NAME>_DIR="$HOME/<rel>"` or
/// `"/<absolute>"` lines, shell-quoted.
fn parse(text: &str, home: &Path) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.trim().split_once('=')?;
            if !(key.starts_with("XDG_") && key.ends_with("_DIR")) {
                return None;
            }
            let value = unquote(value.trim())?;
            let folder = match value.strip_prefix("$HOME") {
                Some(rest) => home.join(rest.trim_start_matches('/')),
                None if value.starts_with('/') => PathBuf::from(value),
                None => return None,
            };
            (folder != home).then_some(folder)
        })
        .collect()
}

/// A double-quoted value with its backslash escapes undone.
fn unquote(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' { chars.next()? } else { c });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_localized_systems_folders_are_read_and_an_unset_one_is_left_out() {
        let text = r#"
# This file is written by xdg-user-dirs-update
XDG_DESKTOP_DIR="$HOME/Рабочий стол"
XDG_DOWNLOAD_DIR="$HOME/Загрузки"
XDG_TEMPLATES_DIR="$HOME/"
XDG_PUBLICSHARE_DIR="$HOME"
XDG_DOCUMENTS_DIR="$HOME/Документы"
XDG_MUSIC_DIR="/data/\"Музыка\""
XDG_PICTURES_DIR=$HOME/unquoted
OTHER="$HOME/x"
XDG_VIDEOS_DIR="relative"
"#;
        let home = Path::new("/home/u");
        assert_eq!(
            parse(text, home),
            [
                home.join("Рабочий стол"),
                home.join("Загрузки"),
                home.join("Документы"),
                PathBuf::from("/data/\"Музыка\""),
            ]
        );
    }

    #[test]
    fn the_file_in_the_config_folder_is_read_and_none_means_no_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join(".config");
        assert!(personal_folders_in(&config, tmp.path()).is_empty());
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("user-dirs.dirs"), "XDG_VIDEOS_DIR=\"$HOME/Видео\"\n").unwrap();
        assert_eq!(
            personal_folders_in(&config, tmp.path()),
            [tmp.path().join("Видео")]
        );
    }
}
