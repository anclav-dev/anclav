//! Native Windows Browser Session Transfer host integration: browser detection,
//! bundled extension sync with per-machine Firefox ID, `anclav-native-host.exe` &
//! manifest generation, HKCU registry keys, daemon `seen` merge, and direct launch.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

use anclav_win_host::WinShellError;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use crate::win_app::WinAppState;
use crate::win_app::mcp_clients::resolve_cli_exe;
use crate::win_app::os_ops::{reject_windows_reparse, reject_windows_reparse_existing_ancestor, reveal_windows_path};
use crate::win_app::ssh_config::{atomic_write_bytes, reject_reparse_chain};
use crate::win_app::win32_fs::{atomic_replace_with_retry, reg_delete_hkcu_key, reg_query_hkcu_default_sz, reg_set_hkcu_default_sz, validate_win_path_lexical};

const HOST_NAME: &str = "app.anclav.transfer";
const HOST_DESC: &str = "Transfer a browser session into an anclav profile";
const DEFAULT_CHROME_ID: &str = "cldmgddemipohbgefdbgjdemdgcoedcc";
const CHROME_ORIGIN: &str = "chrome-extension://";
const EXT_SUBPATH: &str = "extensions/session-transfer";
const EXT_COPY_DIR: &str = "browser-extension";
const NH_DIR: &str = "native-host";
const WRAPPER_EXE: &str = "anclav-native-host.exe";
const LEGACY_WRAPPER_CMD: &str = "anclav-native-host.cmd";
const FF_EXT_MANIFESTS: &[&str] = &["firefox/manifest.json", "manifest.firefox.json"];
const FF_PAGE: &str = "about:debugging#/runtime/this-firefox";
const MOZ_REG: &str = r"Software\Mozilla\NativeMessagingHosts\app.anclav.transfer";
const MAX_MANIFEST_BYTES: usize = 65_536;
const MAX_WRAPPER_EXE_BYTES: u64 = 64 * 1024 * 1024;
const COMPARE_CHUNK_BYTES: usize = 64 * 1024;
const TEMP_ATTEMPTS: usize = 16;
static COPY_LOCK: Mutex<()> = Mutex::new(());
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowserKind { Chrome, Firefox }
impl BrowserKind { const fn as_str(self) -> &'static str { match self { Self::Chrome => "chrome", Self::Firefox => "firefox" } } }
#[derive(Debug, Clone, Copy)]
struct WinBrowserSpec { id: &'static str, label: &'static str, kind: BrowserKind, reg_subkey: &'static str, page: &'static str, exes: &'static [&'static str] }
const fn bspec(id: &'static str, label: &'static str, kind: BrowserKind, reg_subkey: &'static str, page: &'static str, exes: &'static [&'static str]) -> WinBrowserSpec { WinBrowserSpec { id, label, kind, reg_subkey, page, exes } }

const BROWSERS: &[WinBrowserSpec] = &[
    bspec("chrome", "Google Chrome", BrowserKind::Chrome, r"Software\Google\Chrome\NativeMessagingHosts\app.anclav.transfer", "chrome://extensions", &[r"Google\Chrome\Application\chrome.exe"]),
    bspec("edge", "Microsoft Edge", BrowserKind::Chrome, r"Software\Microsoft\Edge\NativeMessagingHosts\app.anclav.transfer", "edge://extensions", &[r"Microsoft\Edge\Application\msedge.exe"]),
    bspec("brave", "Brave", BrowserKind::Chrome, r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\app.anclav.transfer", "brave://extensions", &[r"BraveSoftware\Brave-Browser\Application\brave.exe"]),
    bspec("chromium", "Chromium", BrowserKind::Chrome, r"Software\Chromium\NativeMessagingHosts\app.anclav.transfer", "chrome://extensions", &[r"Chromium\Application\chrome.exe"]),
    bspec("vivaldi", "Vivaldi", BrowserKind::Chrome, r"Software\Vivaldi\NativeMessagingHosts\app.anclav.transfer", "vivaldi://extensions", &[r"Vivaldi\Application\vivaldi.exe"]),
    bspec("firefox", "Firefox", BrowserKind::Firefox, MOZ_REG, FF_PAGE, &[r"Mozilla Firefox\firefox.exe"]),
    bspec("zen", "Zen", BrowserKind::Firefox, MOZ_REG, FF_PAGE, &[r"Zen Browser\zen.exe", r"Programs\Zen Browser\zen.exe"]),
    bspec("librewolf", "LibreWolf", BrowserKind::Firefox, MOZ_REG, FF_PAGE, &[r"LibreWolf\librewolf.exe"]),
];

#[derive(Debug, Clone, Default)]
struct WinBrowserRoots { dirs: Vec<PathBuf> }
impl WinBrowserRoots {
    fn host() -> Self {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join(r"AppData\Local")));
        Self { dirs: [std::env::var_os("ProgramFiles").map(PathBuf::from), std::env::var_os("ProgramFiles(x86)").map(PathBuf::from), local].into_iter().flatten().collect() }
    }
    fn find_browser(&self, spec: &WinBrowserSpec) -> Option<PathBuf> { spec.exes.iter().find_map(|rel| self.dirs.iter().map(|d| d.join(rel.replace('\\', std::path::MAIN_SEPARATOR_STR))).find(|p| reject_windows_reparse(p).is_ok() && p.is_file())) }
}

fn nh_err(detail: impl ToString) -> WinShellError { WinShellError::failed("native_host_failed", detail.to_string()) }
fn value_err(why: &'static str) -> WinShellError { WinShellError { kind: "invalid".into(), code: "nativeHostValue".into(), params: json!({ "why": why }) } }
fn data_dir() -> Result<PathBuf, WinShellError> { std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join(r"AppData\Local"))).map(|p| p.join("anclav")).ok_or_else(|| nh_err("LOCALAPPDATA is unset")) }
fn strip_extended(path: &Path) -> Result<String, WinShellError> { let raw = path.to_str().ok_or_else(|| nh_err("path is not valid UTF-8"))?; Ok(raw.strip_prefix(r"\\?\").unwrap_or(raw).to_owned()) }
fn validate_chrome_id(id: &str) -> Result<(), WinShellError> { (id.len() == 32 && id.bytes().all(|b| matches!(b, b'a'..=b'p'))).then_some(()).ok_or_else(|| value_err("chromeId")) }
fn bundled_ext_dir() -> Option<PathBuf> { std::env::current_exe().ok().and_then(|e| extension_dir_from(&e)) }
fn validate_firefox_id(id: &str) -> Result<(), WinShellError> {
    let uuid = || {
        let b = id.as_bytes();
        if b.len() != 38 || b[0] != b'{' || b[37] != b'}' { return false; }
        let mut p = id[1..37].split('-');
        [8, 4, 4, 4, 12].iter().all(|&n| p.next().is_some_and(|s| s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit()))) && p.next().is_none()
    };
    let email = || {
        let Some((local, dom)) = id.split_once('@') else { return false; };
        if dom.contains('@') || id.contains(['{', '}']) || !dom.contains('.') || local.contains("..") { return false; }
        let ok = |s: &str, e: char, f: fn(u8) -> bool| !s.is_empty() && !s.starts_with(e) && !s.ends_with(e) && s.bytes().all(f);
        ok(local, '.', |b| b.is_ascii_alphanumeric() || b".-_".contains(&b)) && dom.split('.').all(|l| ok(l, '-', |b| b.is_ascii_alphanumeric() || b == b'-'))
    };
    (!id.is_empty() && id.len() <= 128 && (uuid() || email())).then_some(()).ok_or_else(|| value_err("firefoxId"))
}

fn firefox_addon_id(base: &Path) -> Result<String, WinShellError> {
    let path = base.join("firefox-addon-id");
    let read_existing = || -> Result<String, WinShellError> {
        reject_reparse_chain(&path)?;
        let id = fs::read_to_string(&path).map_err(nh_err)?.trim().to_owned();
        validate_firefox_id(&id)?; Ok(id)
    };
    reject_reparse_chain(&path)?;
    if path.symlink_metadata().is_ok() { return read_existing(); }
    ensure_own_dir(base)?;
    let (mut b, tmp) = (rand::random::<[u8; 16]>(), base.join(format!(".ff-id-{}-{:016x}.tmp", std::process::id(), rand::random::<u64>())));
    b[6] = (b[6] & 0x0f) | 0x40; b[8] = (b[8] & 0x3f) | 0x80;
    let h = b.iter().fold(String::with_capacity(32), |mut s, x| { let _ = std::fmt::Write::write_fmt(&mut s, format_args!("{x:02x}")); s });
    let id = format!("{{{}-{}-{}-{}-{}}}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]);
    let write_res = OpenOptions::new().write(true).create_new(true).open(&tmp).and_then(|mut f| f.write_all(format!("{id}\n").as_bytes()).and_then(|()| f.sync_all()));
    if let Err(err) = write_res { let _ = fs::remove_file(&tmp); return Err(nh_err(err)); }
    let link_res = fs::hard_link(&tmp, &path); let _ = fs::remove_file(&tmp);
    match link_res { Ok(()) => Ok(id), Err(e) if e.kind() == ErrorKind::AlreadyExists => read_existing(), Err(e) => Err(nh_err(e)) }
}

fn files_match(a: &Path, b: &Path) -> Result<bool, WinShellError> {
    let (mut fa, mut fb) = (File::open(a).map_err(nh_err)?, File::open(b).map_err(nh_err)?);
    let (la, lb) = (fa.metadata().map_err(nh_err)?.len(), fb.metadata().map_err(nh_err)?.len());
    if la != lb || la > MAX_WRAPPER_EXE_BYTES { return Ok(false); }
    let (mut ba, mut bb, mut total) = (vec![0u8; COMPARE_CHUNK_BYTES], vec![0u8; COMPARE_CHUNK_BYTES], 0u64);
    loop {
        let n = fa.read(&mut ba).map_err(nh_err)?;
        if n == 0 { return Ok(fb.read(&mut bb[..1]).map_err(nh_err)? == 0); }
        total = total.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
        if total > MAX_WRAPPER_EXE_BYTES { return Ok(false); }
        match fb.read_exact(&mut bb[..n]) { Ok(()) => if ba[..n] != bb[..n] { return Ok(false); } Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(false), Err(e) => return Err(nh_err(e)) }
    }
}
fn create_unique_temp(dir: &Path, stem: &str) -> Result<(PathBuf, File), WinShellError> {
    let pid = std::process::id();
    for _ in 0..TEMP_ATTEMPTS {
        let cand = dir.join(format!(".{stem}.{pid}.{:016x}.tmp", rand::random::<u64>()));
        match OpenOptions::new().write(true).create_new(true).open(&cand) { Ok(f) => return Ok((cand, f)), Err(e) if e.kind() == ErrorKind::AlreadyExists => {} Err(e) => return Err(nh_err(e)) }
    }
    Err(nh_err("unable to allocate temporary wrapper file"))
}
fn verify_wrapper_target_slot(wrapper_exe: &Path) -> Result<bool, WinShellError> {
    match fs::symlink_metadata(wrapper_exe) { Ok(m) if m.file_type().is_file() => { reject_windows_reparse(wrapper_exe)?; Ok(true) } Ok(_) => Err(WinShellError::failed("invalid_path", "native host wrapper is not a regular file")), Err(e) if e.kind() == ErrorKind::NotFound => Ok(false), Err(e) => Err(nh_err(e)) }
}
fn remove_legacy_wrapper_cmd(wrapper_dir: &Path) -> Result<(), WinShellError> {
    let legacy = wrapper_dir.join(LEGACY_WRAPPER_CMD);
    reject_windows_reparse_existing_ancestor(&legacy)?;
    let meta = match fs::symlink_metadata(&legacy) { Ok(m) => m, Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()), Err(e) => return Err(nh_err(e)) };
    if meta.file_type().is_file() && reject_windows_reparse(&legacy).is_ok() && let Err(e) = fs::remove_file(&legacy) && e.kind() != ErrorKind::NotFound { return Err(nh_err(e)); }
    Ok(())
}
fn materialize_wrapper_exe(anclav_exe: &Path, wrapper_dir: &Path) -> Result<PathBuf, WinShellError> {
    reject_windows_reparse(anclav_exe)?;
    let src_meta = fs::symlink_metadata(anclav_exe).map_err(nh_err)?;
    if !src_meta.file_type().is_file() { return Err(WinShellError::failed("invalid_path", "anclav.exe is not a regular file")); }
    if src_meta.len() > MAX_WRAPPER_EXE_BYTES { return Err(nh_err("anclav.exe exceeds 64 MiB safety limit")); }
    ensure_own_dir(wrapper_dir)?;
    let wrapper_exe = wrapper_dir.join(WRAPPER_EXE);
    if verify_wrapper_target_slot(&wrapper_exe)? && files_match(anclav_exe, &wrapper_exe)? { remove_legacy_wrapper_cmd(wrapper_dir)?; return Ok(wrapper_exe); }
    let (tmp, mut dst) = create_unique_temp(wrapper_dir, WRAPPER_EXE)?;
    let copy_res = (|| -> io::Result<()> {
        let mut limited = File::open(anclav_exe)?.take(MAX_WRAPPER_EXE_BYTES + 1);
        if io::copy(&mut limited, &mut dst)? > MAX_WRAPPER_EXE_BYTES { return Err(io::Error::other("anclav.exe exceeds 64 MiB safety limit")); }
        dst.sync_all()
    })();
    drop(dst);
    if let Err(err) = copy_res { let _ = fs::remove_file(&tmp); return Err(nh_err(err)); }
    if let Err(err) = verify_wrapper_target_slot(&wrapper_exe) { let _ = fs::remove_file(&tmp); return Err(err); }
    atomic_replace_with_retry(&tmp, &wrapper_exe).map_err(|e| { let _ = fs::remove_file(&tmp); nh_err(e) })?;
    remove_legacy_wrapper_cmd(wrapper_dir)?;
    Ok(wrapper_exe)
}
fn build_manifest_json(kind: BrowserKind, wrapper_path: &str, ids: &[String]) -> Value {
    let (key, allowed): (&str, Vec<String>) = match kind {
        BrowserKind::Chrome => ("allowed_origins", ids.iter().map(|i| format!("{CHROME_ORIGIN}{i}/")).collect()),
        BrowserKind::Firefox => ("allowed_extensions", ids.to_vec()),
    };
    json!({ "name": HOST_NAME, "description": HOST_DESC, "path": wrapper_path, "type": "stdio", key: allowed })
}
fn extension_dir_from(exe: &Path) -> Option<PathBuf> {
    validate_win_path_lexical(exe).ok()?;
    let sub = Path::new("extensions").join("session-transfer");
    let valid = |d: &Path| { let m = d.join("manifest.json"); reject_windows_reparse(d).is_ok() && d.is_dir() && reject_windows_reparse(&m).is_ok() && m.is_file() };
    if let Some(dir) = exe.parent() { for cand in [dir.join(&sub), dir.join("resources").join(&sub)] { if valid(&cand) { return Some(cand); } } }
    exe.ancestors().skip(1).take(6).filter(|a| { let c = a.join("Cargo.toml"); reject_windows_reparse(&c).is_ok() && c.is_file() }).map(|a| a.join(&sub)).find(|c| valid(c))
}

fn sync_extension_copy(source: &Path, base: &Path, firefox_id: &str) -> Result<PathBuf, WinShellError> {
    validate_firefox_id(firefox_id)?;
    reject_windows_reparse(source)?;
    let _guard = COPY_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut files = Vec::new();
    read_ext_tree(source, Path::new(""), &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let version = copy_version(&files);
    for (rel, bytes) in &mut files {
        let norm = rel.to_string_lossy().replace('\\', "/");
        let gecko = FF_EXT_MANIFESTS.contains(&norm.as_str());
        if gecko || norm == "manifest.json" { *bytes = stamp_manifest(bytes, &version, gecko.then_some(firefox_id))?; }
    }
    let dest = base.join(EXT_COPY_DIR);
    ensure_own_dir(&dest)?;
    files.sort_by_key(|(r, _)| match r.to_string_lossy().replace('\\', "/").as_str() { "manifest.json" => 2u8, s if FF_EXT_MANIFESTS.contains(&s) => 1u8, _ => 0u8 });
    for (rel, bytes) in &files {
        let target = dest.join(rel);
        reject_reparse_chain(&target)?;
        if !(fs::symlink_metadata(&target).ok().is_some_and(|m| m.len() == bytes.len() as u64) && fs::read(&target).ok().as_deref() == Some(bytes.as_slice())) { atomic_write_bytes(&target, bytes)?; }
    }
    let keep: BTreeSet<&Path> = files.iter().map(|(r, _)| r.as_path()).collect();
    prune_ext_dir(&dest, Path::new(""), &keep)?;
    Ok(dest)
}
fn read_ext_tree(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<(), WinShellError> {
    for entry in fs::read_dir(root.join(rel)).map_err(nh_err)? {
        let entry = entry.map_err(nh_err)?;
        let (name, path) = (entry.file_name(), entry.path());
        if rel.as_os_str().is_empty() && name == "test" { continue; }
        reject_windows_reparse(&path)?;
        let (kind, child) = (entry.file_type().map_err(nh_err)?, rel.join(&name));
        if kind.is_dir() { read_ext_tree(root, &child, out)?; } else if kind.is_file() { out.push((child, fs::read(&path).map_err(nh_err)?)); }
    }
    Ok(())
}
fn copy_version(files: &[(PathBuf, Vec<u8>)]) -> String {
    let shipped = files.iter().find(|(r, _)| r == Path::new("manifest.json"))
        .and_then(|(_, b)| serde_json::from_slice::<Value>(b).ok()).and_then(|v| v.get("version")?.as_str().map(str::to_owned)).unwrap_or_default();
    let mut parts: Vec<u32> = shipped.split('.').map_while(|p| p.parse::<u16>().ok().map(u32::from)).take(3).collect();
    parts.resize(3, 0);
    let mut h = Sha1::new();
    for (rel, bytes) in files { h.update(rel.to_string_lossy().replace('\\', "/").as_bytes()); h.update([0]); h.update(u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes()); h.update(bytes); }
    let d = h.finalize();
    parts.push(u32::from(u16::from_le_bytes([d[0], d[1]])));
    parts.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
}
fn stamp_manifest(bytes: &[u8], version: &str, gecko_id: Option<&str>) -> Result<Vec<u8>, WinShellError> {
    let mut m: Value = serde_json::from_slice(bytes).map_err(nh_err)?;
    m.as_object_mut().ok_or_else(|| nh_err("manifest must be JSON object"))?.insert("version".into(), Value::String(version.to_owned()));
    if let Some(id) = gecko_id {
        m.pointer_mut("/browser_specific_settings/gecko").and_then(Value::as_object_mut)
            .ok_or_else(|| nh_err("Firefox manifest missing gecko settings"))?.insert("id".into(), Value::String(id.to_owned()));
    }
    Ok((serde_json::to_string_pretty(&m).map_err(nh_err)? + "\n").into_bytes())
}
fn prune_ext_dir(dest: &Path, rel: &Path, keep: &BTreeSet<&Path>) -> Result<(), WinShellError> {
    let dir = dest.join(rel);
    reject_windows_reparse(&dir)?;
    for entry in fs::read_dir(&dir).map_err(nh_err)? {
        let entry = entry.map_err(nh_err)?;
        let (name, path, kind) = (entry.file_name(), entry.path(), entry.file_type().map_err(nh_err)?);
        let child = rel.join(&name);
        if let Err(err) = reject_windows_reparse(&path) {
            if keep.iter().any(|k| k.starts_with(&child)) { return Err(err); }
            if fs::remove_dir(&path).is_err() { let _ = fs::remove_file(&path); }
        } else if kind.is_dir() && keep.iter().any(|k| k.starts_with(&child)) { prune_ext_dir(dest, &child, keep)?; }
        else if kind.is_dir() { reject_windows_reparse(&path)?; fs::remove_dir_all(&path).map_err(nh_err)?; }
        else if !keep.contains(child.as_path()) && !name.to_str().is_some_and(|n| n.starts_with('.') && Path::new(n).extension().is_some_and(|e| e.eq_ignore_ascii_case("tmp"))) { let _ = fs::remove_file(&path); }
    }
    Ok(())
}
fn read_manifest_json(path: &Path) -> Option<Value> {
    reject_windows_reparse(path).ok()?;
    let mut buf = Vec::new();
    File::open(path).ok()?.take(65_537).read_to_end(&mut buf).ok()?;
    if buf.len() > MAX_MANIFEST_BYTES { return None; }
    serde_json::from_slice(&buf).ok()
}
fn inspect_manifest(kind: BrowserKind, path: &Path, wrapper: &str) -> (bool, bool, Vec<String>) {
    let Some(val) = read_manifest_json(path) else { return (false, false, Vec::new()); };
    if val.get("name").and_then(Value::as_str) != Some(HOST_NAME) || val.get("type").and_then(Value::as_str) != Some("stdio") { return (false, false, Vec::new()); }
    let path_ok = val.get("path").and_then(Value::as_str).is_some_and(|p| p.eq_ignore_ascii_case(wrapper) && reject_windows_reparse(Path::new(wrapper)).is_ok() && Path::new(wrapper).is_file());
    let ids = match kind {
        BrowserKind::Chrome => val.get("allowed_origins").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|v| v.as_str()?.strip_prefix(CHROME_ORIGIN)?.strip_suffix('/').map(str::to_owned)).collect(),
        BrowserKind::Firefox => val.get("allowed_extensions").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|v| v.as_str().map(str::to_owned)).collect(),
    };
    (true, path_ok, ids)
}
fn build_status_view(base: &Path, roots: &WinBrowserRoots, cli_ready: bool, ext: Option<&Path>, mut seen: HashMap<String, Value>) -> Value {
    let (wrapper, default_ff) = (base.join(NH_DIR).join(WRAPPER_EXE), firefox_addon_id(base).unwrap_or_default());
    let wrapper_str = strip_extended(&wrapper).unwrap_or_default();
    let (mut allowed_ids, mut browsers) = (Vec::<Value>::new(), Vec::with_capacity(BROWSERS.len()));
    for spec in BROWSERS {
        let (installed, valid_wrapper, ids) = reg_query_hkcu_default_sz(spec.reg_subkey).as_deref()
            .map_or((false, false, Vec::new()), |p| inspect_manifest(spec.kind, Path::new(p), &wrapper_str));
        for id in &ids {
            let k = spec.kind.as_str();
            if !allowed_ids.iter().any(|v| v["kind"] == k && v["id"] == *id) {
                allowed_ids.push(json!({ "id": id, "kind": k, "own": if spec.kind == BrowserKind::Chrome { id == DEFAULT_CHROME_ID } else { *id == default_ff } }));
            }
        }
        browsers.push(json!({
            "id": spec.id, "label": spec.label, "kind": spec.kind.as_str(), "installed": installed, "validWrapper": valid_wrapper,
            "allowedId": ids.first().cloned(), "present": roots.find_browser(spec).is_some(), "seen": seen.remove(spec.id).unwrap_or(Value::Null), "extensionsPage": spec.page,
        }));
    }
    let copy = base.join(EXT_COPY_DIR);
    let ext_ver = read_manifest_json(&copy.join("manifest.json")).and_then(|v| v.get("version")?.as_str().map(str::to_owned));
    json!({
        "cliReady": cli_ready, "wrapperInstalled": reject_windows_reparse(&wrapper).is_ok() && fs::symlink_metadata(&wrapper).is_ok_and(|m| m.file_type().is_file()),
        "extensionAvailable": ext.is_some(), "extensionDisplayPath": ext.map(|_| r"%LOCALAPPDATA%\anclav\browser-extension"),
        "extensionPath": ext.and_then(|_| strip_extended(&copy).ok()), "firefoxManifestPath": ext.and_then(|_| strip_extended(&copy.join("firefox").join("manifest.json")).ok()),
        "extensionVersion": ext_ver, "browsers": browsers, "defaultExtensionId": DEFAULT_CHROME_ID, "defaultFirefoxId": default_ff, "allowedIds": allowed_ids,
    })
}

async fn fetch_daemon_seen(state: &WinAppState) -> HashMap<String, Value> {
    let mut map = HashMap::new();
    if let Ok(val) = state.shell.daemon_call("native_host_status".into(), json!({}), vec![]).await {
        for b in val.get("browsers").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(id), Some(s)) = (b.get("id").and_then(Value::as_str), b.get("seen")) && !s.is_null() { map.insert(id.to_owned(), s.clone()); }
        }
    }
    map
}

/// Returns synchronous Windows Native Messaging host status without daemon contact hints.
pub(crate) fn native_host_status_win() -> Result<Value, WinShellError> { Ok(build_status_view(&data_dir()?, &WinBrowserRoots::host(), resolve_cli_exe().is_ok(), bundled_ext_dir().as_deref(), HashMap::new())) }
/// Returns Windows Native Messaging host registration status merged with daemon contact hints.
pub async fn native_host_status(state: &WinAppState) -> Result<Value, WinShellError> {
    let seen = fetch_daemon_seen(state).await;
    tokio::task::spawn_blocking(move || Ok(build_status_view(&data_dir()?, &WinBrowserRoots::host(), resolve_cli_exe().is_ok(), bundled_ext_dir().as_deref(), seen))).await.map_err(nh_err)?
}

fn write_native_host_files(base: &Path, anclav_exe: &Path, chrome_id: Option<String>, firefox_id: Option<String>) -> Result<(String, String, String), WinShellError> {
    let cid = chrome_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_CHROME_ID.to_owned());
    validate_chrome_id(&cid)?;
    let own_ff = firefox_addon_id(base)?;
    let fid = firefox_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| own_ff.clone());
    validate_firefox_id(&fid)?;
    let nh = base.join(NH_DIR);
    let (w_str, mut c_ids, mut f_ids) = (strip_extended(&materialize_wrapper_exe(anclav_exe, &nh)?)?, vec![cid], vec![fid.clone()]);
    if c_ids[0] != DEFAULT_CHROME_ID { c_ids.push(DEFAULT_CHROME_ID.to_owned()); }
    if f_ids[0] != own_ff { f_ids.push(own_ff); }
    let (c_path, f_path) = (nh.join("chrome.json"), nh.join("firefox.json"));
    for (p, v) in [(&c_path, build_manifest_json(BrowserKind::Chrome, &w_str, &c_ids)), (&f_path, build_manifest_json(BrowserKind::Firefox, &w_str, &f_ids))] {
        atomic_write_bytes(p, (serde_json::to_string_pretty(&v).map_err(nh_err)? + "\n").as_bytes())?;
    }
    Ok((strip_extended(&c_path)?, strip_extended(&f_path)?, fid))
}
fn remove_native_host_files(base: &Path) -> Result<(), WinShellError> {
    let nh = base.join(NH_DIR);
    remove_legacy_wrapper_cmd(&nh)?;
    for file in [WRAPPER_EXE, "chrome.json", "firefox.json"] {
        let p = nh.join(file);
        reject_reparse_chain(&p)?;
        if p.symlink_metadata().is_ok() { reject_windows_reparse(&p)?; let _ = fs::remove_file(&p); }
    }
    Ok(())
}

/// Installs Native Messaging host accepting optional explicit Chromium and Firefox extension IDs.
pub async fn install_native_host_with_ids(state: &WinAppState, chrome_id: Option<String>, firefox_id: Option<String>) -> Result<Value, WinShellError> {
    tokio::task::spawn_blocking(move || {
        let (cli_exe, base) = (resolve_cli_exe()?, data_dir()?);
        let (c_str, f_str, fid) = write_native_host_files(&base, Path::new(&cli_exe), chrome_id, firefox_id)?;
        let mut keys = HashSet::new();
        for b in BROWSERS { if keys.insert(b.reg_subkey) { reg_set_hkcu_default_sz(b.reg_subkey, if b.kind == BrowserKind::Chrome { &c_str } else { &f_str }).map_err(nh_err)?; } }
        if let Some(src) = bundled_ext_dir() { sync_extension_copy(&src, &base, &fid)?; }
        Ok::<(), WinShellError>(())
    }).await.map_err(nh_err)??;
    native_host_status(state).await
}

/// Removes `HKCU` Native Messaging registry keys, manifests, and `anclav-native-host.exe` (plus legacy `.cmd`).
pub async fn uninstall_native_host(state: &WinAppState) -> Result<Value, WinShellError> {
    tokio::task::spawn_blocking(|| {
        let mut deleted = HashSet::new();
        for b in BROWSERS { if deleted.insert(b.reg_subkey) { reg_delete_hkcu_key(b.reg_subkey).map_err(nh_err)?; } }
        remove_native_host_files(&data_dir()?)
    }).await.map_err(nh_err)??;
    native_host_status(state).await
}

/// Syncs the extension copy into `%LOCALAPPDATA%\anclav\browser-extension` and reveals it in Explorer.
pub fn reveal_extension_folder() -> Result<(), WinShellError> {
    let src = bundled_ext_dir().ok_or_else(|| WinShellError { kind: "notFound".into(), code: "missing".into(), params: json!({ "path": EXT_SUBPATH }) })?;
    let base = data_dir()?;
    reveal_windows_path(&strip_extended(&sync_extension_copy(&src, &base, &firefox_addon_id(&base)?)?)?)
}

/// Launches an allowlisted Windows browser `.exe` directly (`"page"` for Firefox, `"browser"` for Chromium).
pub async fn open_browser_extensions(browser_id: String) -> Result<String, WinShellError> {
    tokio::task::spawn_blocking(move || {
        let spec = BROWSERS.iter().find(|b| b.id == browser_id).ok_or_else(|| nh_err(format!("could not open {browser_id}")))?;
        let exe = WinBrowserRoots::host().find_browser(spec).ok_or_else(|| nh_err(format!("could not open {browser_id}")))?;
        reject_windows_reparse(&exe)?;
        let mut cmd = Command::new(&exe);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let opened = if spec.kind == BrowserKind::Firefox { cmd.arg(spec.page); "page" } else { "browser" };
        drop(cmd.spawn().map_err(|_| nh_err(format!("could not open {browser_id}")))?);
        Ok(opened.to_owned())
    }).await.map_err(nh_err)?
}

fn ensure_own_dir(dir: &Path) -> Result<(), WinShellError> {
    reject_windows_reparse_existing_ancestor(dir)?;
    match fs::symlink_metadata(dir) { Ok(m) if m.file_type().is_dir() => Ok(()), Ok(_) => Err(WinShellError::failed("invalid_path", "extension directory is not a folder")), Err(e) if e.kind() == ErrorKind::NotFound => { fs::create_dir_all(dir).map_err(nh_err)?; reject_windows_reparse(dir) } Err(e) => Err(nh_err(e)) }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "browser_transfer_tests.rs"]
mod tests;
