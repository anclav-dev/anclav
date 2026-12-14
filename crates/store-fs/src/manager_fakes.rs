//! Fake `op` and `bw` for the adapters' tests: shell scripts that keep items as
//! files, answer as the real programs do for what Anclav asks, and record every
//! call's arguments and stdin, so a test can see no secret ever went as an
//! argument. Nothing here runs the real programs.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The state of a fake: `items/`, flags (`locked`, `signedout`, `fail`) and the
/// records (`argv`, `stdin`).
#[derive(Debug)]
pub struct Fake {
    pub bin: PathBuf,
    pub state: PathBuf,
}

impl Fake {
    pub fn flag(&self, name: &str, on: bool) {
        let path = self.state.join(name);
        if on {
            fs::write(path, "").unwrap();
        } else {
            drop(fs::remove_file(path));
        }
    }

    /// Every argument of every call.
    pub fn argv(&self) -> String {
        fs::read_to_string(self.state.join("argv")).unwrap_or_default()
    }

    /// Everything given on stdin.
    pub fn stdin(&self) -> String {
        fs::read_to_string(self.state.join("stdin")).unwrap_or_default()
    }
}

/// What every fake starts with: records the call, takes the flags.
const PRELUDE: &str = r#"#!/bin/sh
S="__STATE__"
for a in "$@"; do printf '%s\n' "$a" >> "$S/argv"; done
echo "--" >> "$S/argv"
mkdir -p "$S/items"
fail() { echo "$1" >&2; exit 1; }
input() { cat > "$S/in"; cat "$S/in" >> "$S/stdin"; echo >> "$S/stdin"; }
title() { grep -o 'anclav\.[a-z]*\.[0-9a-f]*\.[0-9a-z-]*' "$1" | head -n 1; }
list() {
  first=1; printf '['
  for f in "$S"/items/*; do
    [ -e "$f" ] || continue
    [ $first = 1 ] || printf ','; first=0; cat "$f"
  done
  printf ']'
}
"#;

/// `op`: items are the JSON it was given, with `"id":<title>` added.
const OP: &str = r#"
[ "$1" = "--account" ] && shift 2
case "$1" in --version) echo "2.30.0"; exit 0;; esac
[ -e "$S/signedout" ] && fail "[ERROR] no accounts configured for use with 1Password CLI"
case "$1 $2" in
  "account list") echo '[{"url":"my.1password.com"}]'; exit 0;;
  "signin ") rm -f "$S/locked"; exit 0;;
esac
[ -e "$S/locked" ] && fail "[ERROR] account is not signed in"
case "$1 $2" in
  "whoami "*) echo '{"account_uuid":"ACC1"}';;
  "vault get") [ -e "$S/vault" ] && echo '{"id":"v1"}' || fail "[ERROR] \"$3\" isn't a vault in this account";;
  "vault create") touch "$S/vault";;
  "item get") [ -e "$S/items/$3" ] && cat "$S/items/$3" || fail "[ERROR] \"$3\" isn't an item";;
  "item create") input; [ -e "$S/fail" ] && fail "[ERROR] boom"
    t=$(title "$S/in"); sed "1s/^{/{\"id\":\"$t\",/" "$S/in" > "$S/items/$t";;
  "item edit") input; sed "1s/^{/{\"id\":\"$3\",/" "$S/in" > "$S/items/$3";;
  "item delete") rm -f "$S/items/$3";;
  "item list") list;;
  *) fail "unknown";;
esac
"#;

/// `bw`: unlocks with `hunter2` read from its stdin; items are the JSON it was
/// given (base64), with `"id":<name>` added.
const BW: &str = r#"
[ "$1" = "--nointeraction" ] && shift
case "$1" in --version) echo "2024.9.0"; exit 0;; esac
[ -e "$S/signedout" ] && fail "You are not logged in."
case "$1" in
  status) [ "$BW_SESSION" = "sess-123" ] && echo '{"status":"unlocked"}' || echo '{"status":"locked"}'; exit 0;;
  unlock) [ "$4" = "/dev/stdin" ] || fail "no password file"
    input; [ "$(head -n 1 "$S/in")" = "hunter2" ] && printf 'sess-123' && exit 0
    fail "Invalid master password.";;
esac
[ "$BW_SESSION" = "sess-123" ] || fail "Vault is locked."
case "$1 $2" in
  "sync ") echo "Syncing complete.";;
  "list folders") [ -e "$S/folder" ] && echo '[{"id":"f1","name":"anclav"}]' || echo '[]';;
  "create folder") input; touch "$S/folder"; echo '{"id":"f1","name":"anclav"}';;
  "list items") list;;
  "create item") input; [ -e "$S/fail" ] && fail "boom"
    base64 -d < "$S/in" > "$S/dec"; t=$(title "$S/dec")
    sed "1s/^{/{\"id\":\"$t\",/" "$S/dec" > "$S/items/$t"; echo '{}';;
  "edit item") input; base64 -d < "$S/in" > "$S/items/$3"; echo '{}';;
  "delete item") rm -f "$S/items/$3";;
  *) fail "unknown";;
esac
"#;

fn make(dir: &Path, name: &str, body: &str) -> Fake {
    let (bin, state) = (dir.join(format!("{name}-bin")), dir.join(format!("{name}-state")));
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&state).unwrap();
    let script = bin.join(name);
    let text = PRELUDE.replace("__STATE__", &state.to_string_lossy()) + body;
    fs::write(&script, text).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    Fake { bin, state }
}

pub fn op(dir: &Path) -> Fake {
    make(dir, "op", OP)
}

pub fn bw(dir: &Path) -> Fake {
    make(dir, "bw", BW)
}
