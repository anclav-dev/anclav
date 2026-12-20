//! The browser's check page (ADR 0013): what the page's own scripts see of the
//! browser, beside what its persona says, a dot per row. Offline: written into
//! the screen's folder (memory) with the configuration the browser started
//! with, opened as a file; nothing is fetched.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::path::Path;

use anyhow::Result;

use crate::browser_view;

/// Where the configuration goes in the page: JSON inside a data block, with
/// every `<` escaped so nothing in it ends the block.
const SLOT: &str = "__EXPECTED__";

const PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>Fingerprint check</title>
<style>
  :root { color-scheme: light dark; font: 14px system-ui, sans-serif; }
  body { max-width: 860px; margin: 2rem auto; padding: 0 1rem; }
  table { border-collapse: collapse; width: 100%; }
  td, th { text-align: left; padding: .4rem .6rem; border-bottom: 1px solid #8884; vertical-align: top; }
  td.v { font-family: ui-monospace, monospace; word-break: break-all; }
  .dot { display: inline-block; width: .6rem; height: .6rem; border-radius: 50%; }
  .ok { background: #2e9e5b; } .off { background: #d4a017; } .info { background: #8888; }
</style>
<h1>Fingerprint check</h1>
<p>What this page sees of the browser, beside what the profile's persona says.</p>
<table><thead><tr><th></th><th>Value</th><th>Page sees</th><th>Persona</th></tr></thead>
<tbody id="rows"></tbody></table>
<script id="expected" type="application/json">__EXPECTED__</script>
<script>
const want = JSON.parse(document.getElementById('expected').textContent);
const rows = document.getElementById('rows');
function row(name, seen, expected) {
  const tr = rows.insertRow();
  const known = expected !== undefined && expected !== null;
  const tone = !known ? 'info' : String(seen) === String(expected) ? 'ok' : 'off';
  tr.insertCell().innerHTML = '<span class="dot ' + tone + '"></span>';
  tr.insertCell().textContent = name;
  const s = tr.insertCell(); s.className = 'v'; s.textContent = String(seen);
  const e = tr.insertCell(); e.className = 'v'; e.textContent = known ? String(expected) : '';
}
const list = v => Array.isArray(v) ? v.join(', ') : v;
row('Time zone', Intl.DateTimeFormat().resolvedOptions().timeZone, want['timezone']);
row('Language', navigator.language, want['navigator.language']);
row('Languages', navigator.languages.join(', '), list(want['navigator.languages']));
row('Screen', screen.width + 'x' + screen.height, want['screen.width'] + 'x' + want['screen.height']);
row('Available screen', screen.availWidth + 'x' + screen.availHeight,
    want['screen.availWidth'] + 'x' + want['screen.availHeight']);
row('Pixel ratio', window.devicePixelRatio, want['window.devicePixelRatio']);
row('Cores', navigator.hardwareConcurrency, want['navigator.hardwareConcurrency']);
row('Platform', navigator.platform);
row('User agent', navigator.userAgent);
row('Automation', navigator.webdriver, false);
row('Do Not Track', navigator.doNotTrack);
row('Global Privacy Control', navigator.globalPrivacyControl);
row('Fonts', (want['fonts'] || []).length + ' allowed');
try {
  const gl = document.createElement('canvas').getContext('webgl');
  const info = gl && gl.getExtension('WEBGL_debug_renderer_info');
  row('WebGL vendor', info ? gl.getParameter(info.UNMASKED_VENDOR_WEBGL) : 'none', want['webGl:vendor']);
  row('WebGL renderer', info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : 'none', want['webGl:renderer']);
} catch (e) { row('WebGL', 'error: ' + e.message); }
const c = document.createElement('canvas'); const x = c.getContext('2d');
x.font = '16px serif'; x.fillText('Fingerprint check ✓', 2, 20); x.fillStyle = '#f60'; x.fillRect(40, 5, 30, 12);
crypto.subtle.digest('SHA-256', new TextEncoder().encode(c.toDataURL())).then(h =>
  row('Canvas image', [...new Uint8Array(h)].slice(0, 8).map(b => b.toString(16).padStart(2, '0')).join('')));
const voices = () => {
  const n = speechSynthesis.getVoices().length;
  const grid = want['voices:speechd'];
  return [n, grid ? 'speech-dispatcher' : 0];
};
setTimeout(() => { const [n, w] = voices(); row('Speech voices', n, w === 0 ? 0 : undefined); }, 500);
navigator.mediaDevices.enumerateDevices().then(d => {
  const count = k => d.filter(x => x.kind === k).length;
  row('Microphones (before a grant)', count('audioinput'), Math.min(1, want['mediaDevices:micros'] || 0));
  row('Cameras (before a grant)', count('videoinput'), Math.min(1, want['mediaDevices:webcams'] || 0));
});
if (typeof RTCPeerConnection === 'undefined') {
  row('WebRTC', 'off');
} else {
  const pc = new RTCPeerConnection({ iceServers: [] });
  const seen = new Set();
  pc.createDataChannel('x');
  pc.onicecandidate = e => {
    if (e.candidate) { const a = e.candidate.address; if (a) seen.add(a); return; }
    row('WebRTC addresses', seen.size ? [...seen].join(', ') : 'none', 'none');
    pc.close();
  };
  pc.createOffer().then(o => pc.setLocalDescription(o));
}
</script>
"#;

/// Writes the page for a browser started with `config` (`CAMOU_CONFIG`).
pub fn write(path: &Path, config: &str) -> Result<()> {
    browser_view::write_view_path(path, page(config).as_bytes(), 0o644)
}

fn page(config: &str) -> String {
    PAGE.replace(SLOT, &config.replace('<', "\\u003c"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_cannot_end_its_block() {
        let p = page(r#"{"a":"</script><script>alert(1)</script>"}"#);
        assert_eq!(p.matches("</script>").count(), PAGE.matches("</script>").count());
        assert!(p.contains(r"\u003c/script>"), "escaped inside the block");
        assert!(!p.contains(SLOT));
        let lower = p.to_lowercase();
        assert!(!lower.contains("anclav") && !lower.contains("enclave"));
    }

    #[test]
    fn write_replaces_planted_symlink_without_modifying_target() {
        use std::fs;
        use std::os::unix::fs::{PermissionsExt, symlink};

        let view = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("secret.html");
        fs::write(&target, "untouched").unwrap();

        let check_file = view.path().join("check.html");
        symlink(&target, &check_file).unwrap();

        write(&check_file, r#"{"timezone":"UTC"}"#).unwrap();

        assert_eq!(fs::read_to_string(&target).unwrap(), "untouched");
        let meta = fs::symlink_metadata(&check_file).unwrap();
        assert!(meta.file_type().is_file());
        assert_eq!(meta.permissions().mode() & 0o777, 0o644);
        assert!(fs::read_to_string(&check_file).unwrap().contains("UTC"));
    }
}
