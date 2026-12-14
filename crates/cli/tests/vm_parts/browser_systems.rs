//! The browser claiming Linux, Windows and then macOS in a real machine (part
//! of the `vm` test binary, ADR 0013): on Linux a page sees the open fonts a
//! Linux desktop has (the `DejaVu`, Liberation and Noto families), and no
//! other system's; for Windows and macOS each system's user agent and
//! platform, and the person's fonts of it, taken with `anclav browser fonts`,
//! are there while one not taken, and the other system's, are not. On each, the
//! screen's free area is the persona's (the claimed system's bar), and on
//! Windows and macOS WebGL's limits, extensions and precisions are the claimed
//! GPU's. The fonts are stand-ins made here, a square of its own width for
//! every letter under a system font's family name: no real Microsoft or Apple
//! font is used or kept.

use std::net::TcpStream;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use anclav_domain::{BrowserPersona, Device, Resources};
use serde_json::{Value, json};

use super::{Anclav, one_vm, support};

static SITE_PORT: AtomicU16 = AtomicU16::new(0);

fn to_site(_: &str, _: u16) -> std::io::Result<TcpStream> {
    TcpStream::connect(("127.0.0.1", SITE_PORT.load(Ordering::Relaxed)))
}

/// Says what the browser claims and how wide a line of text is in each family
/// alone and before a fallback (Tahoma, then Avenir: a family that is not
/// there measures as its fallback), and what `document.fonts.check` says; and
/// which of `families` are there (a family that is not measures as each
/// generic one it is put before).
const PAGE: &str = r#"<!doctype html><title>t</title><script>
const names = ["Segoe UI", "Tahoma", "Cambria Math", "Helvetica Neue", "Avenir"];
const families = ["DejaVu Sans", "DejaVu Serif", "Liberation Sans", "Liberation Serif",
  "Liberation Mono", "Noto Sans", "Noto Serif", "Noto Sans Mono", "Segoe UI", "Helvetica Neue"];
const ctx = document.createElement("canvas").getContext("2d");
const width = f => { ctx.font = f; return ctx.measureText("mmmmmmmmmmlli").width; };
const each = f => Object.fromEntries(names.map(n => [n, f(n)]));
const there = n => ["monospace", "serif", "sans-serif"].some(g => width(`72px "${n}", ${g}`) != width(`72px ${g}`));
const gl = document.createElement("canvas").getContext("webgl");
const gl2 = document.createElement("canvas").getContext("webgl2");
document.fonts.ready.then(() => fetch("/report", {method: "POST", body: JSON.stringify({
  avail: [screen.availWidth, screen.availHeight, screen.availLeft, screen.availTop],
  gl: {renderer: gl.getParameter(gl.getExtension("WEBGL_debug_renderer_info").UNMASKED_RENDERER_WEBGL),
    maxTexture: gl.getParameter(gl.MAX_TEXTURE_SIZE), viewport: Array.from(gl.getParameter(gl.MAX_VIEWPORT_DIMS)),
    extensions: gl.getSupportedExtensions(),
    high: gl.getShaderPrecisionFormat(gl.FRAGMENT_SHADER, gl.HIGH_FLOAT).precision},
  gl2: gl2 && {extensions: gl2.getSupportedExtensions(), samples: gl2.getParameter(gl2.MAX_SAMPLES)},
  there: families.filter(there),
  ua: navigator.userAgent,
  platform: navigator.platform,
  oscpu: navigator.oscpu,
  alone: each(n => width(`72px "${n}"`)),
  tahoma: each(n => width(`72px "${n}", "Tahoma"`)),
  avenir: each(n => width(`72px "${n}", "Avenir"`)),
  check: each(n => document.fonts.check(`16px "${n}"`)),
})}));
</script>"#;

const ID: &str = "systems-test";
/// The page's line, 13 letters at 72 px: as wide as 936 px for each em of
/// the letters' advance.
const LINE_PX_PER_EM: f64 = 13.0 * 72.0;

fn visit(e: &Anclav, site: &support::Site) -> Value {
    let from = site.posted.all().len();
    e.ok(&["browser", ID, "--url", "http://report.example/"]);
    let t = Instant::now();
    let r = loop {
        if let Some(r) = site.posted.all().get(from) {
            break serde_json::from_str::<Value>(r).unwrap();
        }
        assert!(t.elapsed() < Duration::from_secs(120), "the page never reported");
        std::thread::sleep(Duration::from_millis(200));
    };
    eprintln!("the page reported: {r}");
    e.ok(&["browser", ID, "--close"]);
    r
}

/// The page saw the free area and, where the persona names a GPU with its
/// recorded values, those: what the profile's persona resolves to now.
fn sees_the_persona(e: &Anclav, r: &Value) {
    let file = std::fs::read_to_string(e.data().join(format!("profiles/{ID}/profile.json"))).unwrap();
    let profile: Value = serde_json::from_str(&file).unwrap();
    let persona: BrowserPersona = serde_json::from_value(profile["browser"].clone()).unwrap();
    let device: Device = serde_json::from_value(profile["device"].clone()).unwrap();
    let resources: Resources = serde_json::from_value(profile["resources"].clone()).unwrap();
    let c = persona.resolve(&device, &resources, None).config;
    let avail = [
        "screen.availWidth",
        "screen.availHeight",
        "screen.availLeft",
        "screen.availTop",
    ];
    assert_eq!(r["avail"], json!(avail.map(|k| &c[k])), "the free area: {r}");
    let Some(params) = c.get("webGl:parameters") else {
        return;
    };
    let (gl, gl2) = (&r["gl"], &r["gl2"]);
    assert_eq!(gl["renderer"], c["webGl:renderer"], "{gl}");
    assert_eq!(
        (&gl["maxTexture"], &gl["viewport"]),
        (&params["3379"], &params["3386"]),
        "{gl}"
    );
    assert_eq!(gl["extensions"], c["webGl:supportedExtensions"], "{gl}");
    assert_eq!(
        gl["high"],
        c["webGl:shaderPrecisionFormats"]["35632,36338"]["precision"]
    );
    assert_eq!(gl2["extensions"], c["webGl2:supportedExtensions"], "{gl2}");
    assert_eq!(gl2["samples"], c["webGl2:parameters"]["36183"], "{gl2}");
}

/// Takes stand-ins of `families` (each with its letters this many ems wide)
/// as `system`'s fonts.
fn take(e: &Anclav, system: &str, families: &[(&str, u16)]) {
    let dir = e.home.path().join(format!("fonts-{system}"));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (family, ems)) in families.iter().enumerate() {
        std::fs::write(dir.join(format!("stand-in-{i}.ttf")), stand_in(family, *ems)).unwrap();
    }
    let said = e.ok(&["browser", "fonts", system, "--from", dir.to_str().unwrap()]);
    assert!(said.contains(&format!("{} families", families.len())), "{said}");
}

/// `family` in `of` (`alone`, `tahoma`, `avenir`) is `ems` wide a letter.
fn is_wide(r: &Value, of: &str, family: &str, ems: u16) -> bool {
    let px = r[of][family].as_f64().unwrap();
    (px - f64::from(ems) * LINE_PX_PER_EM).abs() < 2.0
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn each_system_shows_its_user_agent_and_its_fonts() {
    let _one = one_vm();
    let site = support::site(PAGE);
    SITE_PORT.store(site.port, Ordering::Relaxed);
    let proxy = support::socks5_to("tester", "pw-systems", to_site);
    let e = Anclav::with_browser("Systems Test", ID, &[]);
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-systems").unwrap();
    let exit = format!("socks5://tester@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        ID,
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    e.ok(&["start", ID]);
    let lin = visit(&e, &site);
    sees_the_persona(&e, &lin);
    assert_eq!(
        lin["there"],
        serde_json::json!([
            "DejaVu Sans",
            "DejaVu Serif",
            "Liberation Sans",
            "Liberation Serif",
            "Liberation Mono",
            "Noto Sans",
            "Noto Serif",
            "Noto Sans Mono"
        ]),
        "a Linux desktop's open fonts, no other system's: {lin}"
    );
    e.ok(&["stop", ID]);

    let none = e.ok(&["browser", "fonts", "windows", "--status"]);
    assert!(
        none.contains("no fonts taken") && none.contains("Segoe UI"),
        "{none}"
    );

    take(&e, "windows", &[("Segoe UI", 2), ("Tahoma", 3)]);
    e.ok(&["browser-set", ID, "--os", "windows"]);
    e.ok(&["start", ID]);
    let win = visit(&e, &site);
    sees_the_persona(&e, &win);
    assert_eq!(win["avail"][3], 0, "Windows' bar is below: {win}");
    assert!(
        win["ua"]
            .as_str()
            .unwrap()
            .contains("Windows NT 10.0; Win64; x64"),
        "{win}"
    );
    assert_eq!(
        (&win["platform"], &win["oscpu"]),
        (&"Win32".into(), &"Windows NT 10.0; Win64; x64".into())
    );
    assert!(
        is_wide(&win, "alone", "Segoe UI", 2) && is_wide(&win, "alone", "Tahoma", 3),
        "{win}"
    );
    assert_eq!(
        (&win["check"]["Segoe UI"], &win["check"]["Tahoma"]),
        (&true.into(), &true.into())
    );
    assert!(is_wide(&win, "tahoma", "Cambria Math", 3), "not taken: {win}");
    assert!(is_wide(&win, "tahoma", "Helvetica Neue", 3), "a Mac's: {win}");
    e.ok(&["stop", ID]);

    take(&e, "macos", &[("Helvetica Neue", 2), ("Avenir", 3)]);
    e.ok(&["browser-set", ID, "--os", "macos"]);
    e.ok(&["start", ID]);
    let mac = visit(&e, &site);
    sees_the_persona(&e, &mac);
    assert_eq!(mac["avail"][3], 25, "macOS' menu bar: {mac}");
    assert!(
        mac["ua"]
            .as_str()
            .unwrap()
            .contains("Macintosh; Intel Mac OS X 10.15"),
        "{mac}"
    );
    assert_eq!(mac["platform"], "MacIntel", "{mac}");
    assert!(
        is_wide(&mac, "alone", "Helvetica Neue", 2) && is_wide(&mac, "alone", "Avenir", 3),
        "{mac}"
    );
    assert!(
        is_wide(&mac, "avenir", "Segoe UI", 3),
        "Windows' fonts are not a Mac's: {mac}"
    );
    e.ok(&["stop", ID]);
}

/// Glyphs: none for .notdef, then a square for each printable ASCII letter.
const GLYPHS: u16 = 96;
/// Negative values as their two's complement.
const MINUS_100: u16 = 0u16.wrapping_sub(100);
const MINUS_200: u16 = 0u16.wrapping_sub(200);
const MINUS_500: u16 = 0u16.wrapping_sub(500);

fn be16(xs: &[u16]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_be_bytes()).collect()
}

/// A TrueType font named `family` whose every printable ASCII letter is a
/// square `ems` wide: enough for fontconfig and the browser to take it as
/// that family, and for a page to tell it from any other.
fn stand_in(family: &str, ems: u16) -> Vec<u8> {
    let advance = ems * 1000;
    let (glyf, loca) = glyphs();
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"OS/2", os2(advance)),
        (b"cmap", cmap()),
        (b"glyf", glyf),
        (b"head", head()),
        (b"hhea", hhea(advance)),
        (b"hmtx", hmtx(advance)),
        (b"loca", loca),
        (
            b"maxp",
            be16(&[1, 0, GLYPHS, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]),
        ),
        (b"name", names(family)),
        (
            b"post",
            [be16(&[3, 0, 0, 0, MINUS_100, 50]), vec![0; 20]].concat(),
        ),
    ];
    let count = u16::try_from(tables.len()).unwrap();
    let mut font = be16(&[1, 0, count, 128, 3, count * 16 - 128]);
    let mut at = 12 + 16 * tables.len();
    let mut body: Vec<u8> = Vec::new();
    for (tag, data) in &mut tables {
        font.extend(*tag);
        font.extend([0; 4]);
        font.extend(u32::try_from(at).unwrap().to_be_bytes());
        font.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        data.resize(data.len().next_multiple_of(4), 0);
        at += data.len();
        body.extend(data.iter());
    }
    font.extend(body);
    font
}

/// `glyf` and its short `loca`: a square of one contour, four points on the curve.
fn glyphs() -> (Vec<u8>, Vec<u8>) {
    let square = [
        be16(&[1, 0, 0, 500, 500, 3, 0]),
        vec![1, 1, 1, 1],
        be16(&[0, 500, 0, MINUS_500]),
        be16(&[0, 0, 500, 0]),
    ]
    .concat();
    let (mut glyf, mut loca) = (Vec::new(), be16(&[0, 0]));
    for _ in 1..GLYPHS {
        glyf.extend(&square);
        loca.extend(be16(&[u16::try_from(glyf.len() / 2).unwrap()]));
    }
    (glyf, loca)
}

fn head() -> Vec<u8> {
    [
        be16(&[1, 0, 1, 0, 0, 0, 0x5F0F, 0x3CF5, 0x000B, 1000]),
        vec![0; 16],
        be16(&[0, 0, 500, 500, 0, 8, 2, 0, 0]),
    ]
    .concat()
}

fn hhea(advance: u16) -> Vec<u8> {
    let mut t = be16(&[1, 0, 800, MINUS_200, 0, advance, 0, 0, 500, 1, 0, 0]);
    t.extend(be16(&[0, 0, 0, 0, 0, 1]));
    t
}

/// One advance for every glyph, then each one's left side bearing.
fn hmtx(advance: u16) -> Vec<u8> {
    let mut t = be16(&[advance, 0]);
    t.extend(be16(&vec![0; usize::from(GLYPHS) - 1]));
    t
}

/// Format 4: 0x20–0x7E to glyphs 1–95, and the closing segment.
fn cmap() -> Vec<u8> {
    let mut t = be16(&[0, 1, 3, 1, 0, 12]);
    t.extend(be16(&[4, 32, 0, 4, 4, 1, 0, 0x7E, 0xFFFF, 0]));
    t.extend(be16(&[0x20, 0xFFFF, 1u16.wrapping_sub(0x20), 1, 0, 0]));
    t
}

/// `OS/2` version 4: a regular weight, Latin, its metrics.
fn os2(advance: u16) -> Vec<u8> {
    [
        be16(&[4, advance, 400, 5, 0]),
        vec![0; 32],
        be16(&[0, 1, 0, 0, 0, 0, 0, 0]),
        b"NONE".to_vec(),
        be16(&[0x40, 0x20, 0x7E, 800, MINUS_200, 0, 800, 200, 0, 1, 0, 0]),
        be16(&[500, 700, 0, 0x20, 0]),
    ]
    .concat()
}

/// A `name` table: family, style, full and PostScript names, as Windows reads them.
fn names(family: &str) -> Vec<u8> {
    let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let postscript: String = family.chars().filter(|c| !c.is_whitespace()).collect();
    let strings = [
        (1u16, utf16(family)),
        (2, utf16("Regular")),
        (4, utf16(family)),
        (6, utf16(&postscript)),
    ];
    let mut table = Vec::new();
    let count = u16::try_from(strings.len()).unwrap();
    for v in [0, count, 6 + 12 * count] {
        table.extend(v.to_be_bytes());
    }
    let mut offset = 0u16;
    for (id, s) in &strings {
        let len = u16::try_from(s.len()).unwrap();
        for v in [3u16, 1, 0x409, *id, len, offset] {
            table.extend(v.to_be_bytes());
        }
        offset += len;
    }
    for (_, s) in strings {
        table.extend(s);
    }
    table
}

/// The stand-in reads back as its family with the same parser the app uses.
#[test]
fn a_stand_in_names_its_family() {
    let font = stand_in("Segoe UI", 2);
    let families = anclav_domain::font_families(&mut |at, len| {
        let at = usize::try_from(at).ok()?;
        font.get(at..at + len).map(<[u8]>::to_vec)
    });
    assert_eq!(families, Some(vec!["Segoe UI".to_owned()]));
}
