//! The browser's geometry in a real machine (part of the `vm` test binary, ADR
//! 0013): the screen, the area a desktop's panel leaves, the window and its
//! page are the persona's, to a page's scripts and to its layout, and the
//! display the person sees is that screen, not only a number told to pages.
//! Firefox's frame is 85 px tall, or 73 in a window under 720 px (its
//! compact density); each kind of window is drawn and checked, the one Firefox
//! could leave at either density among them.

use std::net::TcpStream;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use anclav_domain::{BrowserPersona, Density, Device, Geometry, Resources};

use super::{Anclav, one_vm, support};

static SITE_PORT: AtomicU16 = AtomicU16::new(0);

fn to_site(_: &str, _: u16) -> std::io::Result<TcpStream> {
    TcpStream::connect(("127.0.0.1", SITE_PORT.load(Ordering::Relaxed)))
}

/// What a page's scripts read, and what its layout measures (media queries and
/// a box over the whole viewport, which no key of the persona sets), once the
/// browser has finished sizing its window. Taller than any window, so a
/// scrollbar that takes room would show.
const PAGE: &str = r#"<!doctype html><title>g</title>
<body style="margin:0"><div id="all" style="position:fixed;inset:0"></div><div style="height:4000px"></div>
<script>
const mq = (f, unit) => {
  let lo = 0, hi = 10000;
  while (lo < hi) {
    const m = (lo + hi + 1) >> 1;
    if (matchMedia("(min-" + f + ": " + m + unit + ")").matches) lo = m; else hi = m - 1;
  }
  return lo;
};
setTimeout(() => {
  const box = document.getElementById("all").getBoundingClientRect();
  fetch("/report", {method: "POST", body: JSON.stringify({
    screen: [screen.width, screen.height],
    avail: [screen.availWidth, screen.availHeight, screen.availLeft, screen.availTop],
    outer: [outerWidth, outerHeight],
    inner: [innerWidth, innerHeight],
    at: [screenX, screenY],
    contentAt: [mozInnerScreenX, mozInnerScreenY],
    ratio: devicePixelRatio,
    visual: [visualViewport.width, visualViewport.height],
    client: [document.documentElement.clientWidth, document.documentElement.clientHeight],
    layout: [box.width, box.height],
    media: [mq("width", "px"), mq("height", "px")],
    device: [mq("device-width", "px"), mq("device-height", "px")],
  })});
}, 7000);
</script>"#;

const ID: &str = "geometry-test";

/// The persona the profile has now and the configuration it resolves to.
fn persona(e: &Anclav) -> (BrowserPersona, serde_json::Map<String, serde_json::Value>) {
    let file = std::fs::read_to_string(e.data().join(format!("profiles/{ID}/profile.json"))).unwrap();
    let v: serde_json::Value = serde_json::from_str(&file).unwrap();
    let p: BrowserPersona = serde_json::from_value(v["browser"].clone()).unwrap();
    let device: Device = serde_json::from_value(v["device"].clone()).unwrap();
    let resources: Resources = serde_json::from_value(v["resources"].clone()).unwrap();
    let config = p.resolve(&device, &resources, None).config;
    (p, config)
}

/// Opens the page in a browser started now and waits for its report.
fn visit(e: &Anclav, site: &support::Site) -> serde_json::Value {
    let from = site.posted.all().len();
    e.ok(&["browser", ID, "--url", "http://report.example/"]);
    let t = Instant::now();
    let r = loop {
        if let Some(r) = site.posted.all().get(from) {
            break serde_json::from_str::<serde_json::Value>(r).unwrap();
        }
        assert!(t.elapsed() < Duration::from_secs(120), "the page never reported");
        std::thread::sleep(Duration::from_millis(200));
    };
    eprintln!("the page reported: {r}");
    r
}

/// The size the display server was started with, as its command line says.
fn display(e: &Anclav) -> String {
    let line = e.ok(&[
        "ssh",
        ID,
        "for p in /proc/[0-9]*; do tr '\\0' ' ' < $p/cmdline 2>/dev/null; echo; done | grep '^Xvnc '",
    ]);
    eprintln!("the display server: {line}");
    let at = line.split_whitespace().skip_while(|w| *w != "-geometry").nth(1);
    at.unwrap_or_default().to_owned()
}

/// What the page saw against what the persona says.
fn sees_the_persona(e: &Anclav, r: &serde_json::Value, shown: &str) {
    let (person, cfg) = persona(e);
    let geom = person.geometry();
    let k = |name: &str| cfg[name].as_f64().unwrap();
    let pair = |a: &str, b: &str| serde_json::json!([k(a), k(b)]);
    let num = |v: &serde_json::Value| {
        serde_json::json!(
            v.as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_f64().unwrap())
                .collect::<Vec<_>>()
        )
    };
    assert_eq!(num(&r["screen"]), pair("screen.width", "screen.height"), "{r}");
    assert_eq!(
        num(&r["avail"]),
        serde_json::json!([
            k("screen.availWidth"),
            k("screen.availHeight"),
            k("screen.availLeft"),
            k("screen.availTop")
        ]),
        "{r}"
    );
    assert_eq!(
        num(&r["outer"]),
        serde_json::json!([f64::from(geom.outer.0), f64::from(geom.outer.1)]),
        "{r}"
    );
    assert_eq!(num(&r["at"]), pair("window.screenX", "window.screenY"), "{r}");
    let inner = num(&r["inner"]);
    let outer = r["outer"].as_array().unwrap();
    let inner_arr = r["inner"].as_array().unwrap();
    assert!(
        inner_arr[0].as_f64().unwrap() <= outer[0].as_f64().unwrap(),
        "{r}"
    );
    assert!(
        inner_arr[1].as_f64().unwrap() <= outer[1].as_f64().unwrap(),
        "{r}"
    );
    assert!(outer[0].as_f64().unwrap() <= k("screen.availWidth"), "{r}");
    assert!(outer[1].as_f64().unwrap() <= k("screen.availHeight"), "{r}");
    assert!(
        k("window.screenX") + outer[0].as_f64().unwrap() <= k("screen.width"),
        "{r}"
    );
    assert!(
        k("window.screenY") + outer[1].as_f64().unwrap() <= k("screen.height"),
        "{r}"
    );
    // The page lays out at the live window size, and Xvnc starts at geom.outer.
    for seen in ["visual", "client", "layout", "media"] {
        assert_eq!(num(&r[seen]), inner, "{seen}: {r}");
    }
    assert_eq!(num(&r["device"]), pair("screen.width", "screen.height"), "{r}");
    assert_eq!(r["ratio"].as_f64(), Some(k("window.devicePixelRatio")), "{r}");
    assert_eq!(
        shown,
        format!("{}x{}", geom.outer.0, geom.outer.1),
        "the display starts at the initial clamped viewport"
    );
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn the_page_sees_and_lays_out_at_the_personas_geometry() {
    let _one = one_vm();
    let site = support::site(PAGE);
    SITE_PORT.store(site.port, Ordering::Relaxed);
    let proxy = support::socks5_to("tester", "pw-geometry", to_site);
    let e = Anclav::with_browser("Geometry Test", ID, &[]);
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-geometry").unwrap();
    let exit = format!("socks5://tester@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        ID,
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    // One the panels' free area clamps (windows are drawn around 1280×800, never
    // maximized); a smaller window placed on X11 at the normal density; one
    // small enough for the compact one; and one as tall as Firefox's own choice
    // would leave at either.
    renew_until(&e, |g| {
        let free = (
            g.screen.0 - g.desktop.left,
            g.screen.1 - g.desktop.top - g.desktop.bottom,
        );
        g.outer.0 == free.0 || g.outer.1 == free.1
    });
    e.ok(&["start", ID]);
    check(&e, &site);
    renew_until(&e, |g| {
        !g.desktop.wayland && g.at != (g.desktop.left, g.desktop.top) && g.density == Density::Normal
    });
    check(&e, &site);
    renew_until(&e, |g| g.density == Density::Compact);
    check(&e, &site);
    renew_until(&e, |g| (BOTH_DENSITIES.0..BOTH_DENSITIES.1).contains(&g.outer.1));
    check(&e, &site);
    e.ok(&["stop", ID]);
}

/// Window heights Firefox's automatic density would leave at either frame,
/// depending on how the window got there (85 px of frame over 720, 73 under).
const BOTH_DENSITIES: (u16, u16) = (708, 732);
/// Enough draws to find the rarest kind above (about one in twenty).
const DRAWS: usize = 300;

/// Draws new fingerprints until the persona's window is of the kind `wanted`,
/// so each kind is checked whatever the draws.
fn renew_until(e: &Anclav, wanted: fn(&Geometry) -> bool) {
    let found = (0..DRAWS).any(|_| {
        e.ok(&["browser-set", ID, "--new"]);
        wanted(&persona(e).0.geometry())
    });
    assert!(found, "no such window in {DRAWS} draws");
}

/// The window the page and the display show is the persona's.
fn check(e: &Anclav, site: &support::Site) {
    let report = visit(e, site);
    let shown = display(e);
    e.ok(&["browser", ID, "--close"]);
    sees_the_persona(e, &report, &shown);
}
