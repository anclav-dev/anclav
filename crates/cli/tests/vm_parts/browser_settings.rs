//! The browser's settings and data in a real machine (part of the `vm` test
//! binary, ADR 0013): what `browser-set` chose is what a page sees; cookies go
//! out to a file only the person can read, are cleared, and come back in, with
//! one added from a cookies.txt, while what the site kept apart from cookies
//! stays; the check page opens.

use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use super::{Anclav, one_vm, support};

static SITE_PORT: AtomicU16 = AtomicU16::new(0);

fn to_site(_: &str, _: u16) -> std::io::Result<TcpStream> {
    TcpStream::connect(("127.0.0.1", SITE_PORT.load(Ordering::Relaxed)))
}

/// Says what the browser shows of itself and what the site kept, then keeps a
/// cookie and local storage.
const PAGE: &str = r#"<!doctype html><title>t</title><script>
const tried = f => { try { return f(); } catch (e) { return "error: " + e.message; } };
const gl = tried(() => document.createElement("canvas").getContext("webgl"));
const info = tried(() => gl && gl.getExtension("WEBGL_debug_renderer_info"));
Promise.resolve().then(() => {
  fetch("/report", {method: "POST", body: JSON.stringify({
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    languages: navigator.languages,
    cores: navigator.hardwareConcurrency,
    screen: screen.width + "x" + screen.height,
    dnt: navigator.doNotTrack,
    dark: matchMedia("(prefers-color-scheme: dark)").matches,
    webrtc: typeof RTCPeerConnection,
    voices: tried(() => speechSynthesis.getVoices().length),
    renderer: tried(() => gl.getParameter(info.UNMASKED_VENDOR_WEBGL) + " / " + gl.getParameter(info.UNMASKED_RENDERER_WEBGL)),
    cookie: document.cookie,
    ls: localStorage.getItem("k"),
  })});
  document.cookie = "site=1; max-age=86400; path=/";
  localStorage.setItem("k", "v");
});
</script>"#;

const ID: &str = "settings-test";

/// The next report of the page after the first `from`.
fn report(site: &support::Site, from: usize) -> serde_json::Value {
    let t = Instant::now();
    loop {
        if let Some(r) = site.posted.all().get(from) {
            return serde_json::from_str(r).unwrap();
        }
        assert!(t.elapsed() < Duration::from_secs(120), "the page never reported");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Opens the page in a browser started now (the last one closed) and waits for it.
fn visit(e: &Anclav, site: &support::Site) -> serde_json::Value {
    let from = site.posted.all().len();
    e.ok(&["browser", ID, "--url", "http://report.example/"]);
    let r = report(site, from);
    eprintln!("the page reported: {r}");
    // The page's writes are done before the browser closes.
    std::thread::sleep(Duration::from_secs(1));
    e.ok(&["browser", ID, "--close"]);
    r
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn browser_settings_reach_the_page_and_cookies_go_out_and_back_in() {
    let _one = one_vm();
    let site = support::site(PAGE);
    SITE_PORT.store(site.port, Ordering::Relaxed);
    let proxy = support::socks5_to("tester", "pw-settings", to_site);
    let e = Anclav::with_browser("Settings Test", ID, &[]);
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-settings").unwrap();
    let exit = format!("socks5://tester@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        ID,
        "--cores",
        "4",
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    let refused = e.run(&["browser-set", ID, "--cores", "8"]);
    assert!(!refused.status.success(), "more cores than the machine has");
    e.ok(&[
        "browser-set",
        ID,
        "--languages",
        "fr-FR,fr,en",
        "--timezone",
        "Europe/Paris",
        "--cores",
        "2",
        "--screen",
        "1366x768",
        "--dnt",
        "on",
        "--webrtc",
        "off",
        "--theme",
        "light",
        "--restore-session",
        "off",
    ]);
    e.ok(&["start", ID]);

    cookies_before_the_first_start(&e);
    settings_reach_the_page(&visit(&e, &site));
    cookies_out_and_back(&e);

    let again = visit(&e, &site);
    let cookie = again["cookie"].as_str().unwrap();
    assert!(
        cookie.contains("site=1") && cookie.contains("added=yes"),
        "{again}"
    );
    assert_eq!(
        again["ls"], "v",
        "what the site kept apart from cookies stays: {again}"
    );

    // The browser's data is only worked on while it is closed.
    e.ok(&["browser", ID, "--check"]);
    let busy = e.run(&["browser", "cookies", "clear", ID, "all"]);
    assert!(!busy.status.success(), "refused while the browser is open");
    e.ok(&["browser", ID, "--close"]);
    e.ok(&["browser", "cookies", "clear", ID, "all"]);
    let last = visit(&e, &site);
    assert_eq!(
        (&last["cookie"], &last["ls"]),
        (&"".into(), &serde_json::Value::Null),
        "{last}"
    );
    e.ok(&["stop", ID]);
}

/// What `browser-set` chose, as the page sees it.
fn settings_reach_the_page(first: &serde_json::Value) {
    assert_eq!(first["tz"], "Europe/Paris", "{first}");
    assert_eq!(
        first["languages"],
        serde_json::json!(["fr-FR", "fr", "en"]),
        "{first}"
    );
    assert_eq!(
        (&first["cores"], &first["screen"]),
        (&2.into(), &"1366x768".into()),
        "{first}"
    );
    assert_eq!(
        (&first["dnt"], &first["webrtc"]),
        (&"1".into(), &"undefined".into()),
        "{first}"
    );
    assert_eq!(first["voices"], 0, "no voices of speech-dispatcher: {first}");
    assert_eq!(first["dark"], false, "light, as chosen: {first}");
    // The persona's pair, drawn from those of real Linux machines.
    assert!(
        anclav_domain::WEBGL_PAIRS
            .iter()
            .any(|(vendor, renderer)| first["renderer"] == format!("{vendor} / {renderer}")),
        "a real pair: {first}"
    );
    assert_eq!(first["cookie"], "", "{first}");
}

/// Into a browser that never started: its profile folder is made as its first
/// start would (the user's), and the browser then starts on it.
fn cookies_before_the_first_start(e: &Anclav) {
    let txt = e.home.path().join("first.txt");
    std::fs::write(&txt, "first.example\tFALSE\t/\tFALSE\t4102444800\tearly\tyes\n").unwrap();
    assert!(
        e.ok(&["browser", "cookies", "import", ID, txt.to_str().unwrap()])
            .contains("imported 1")
    );
    let owner = e.ok(&[
        "ssh",
        ID,
        "stat -c %U ~/.local/share/browser ~/.local/share/browser/cookies.sqlite",
    ]);
    let me = e.ok(&["ssh", ID, "id -un"]);
    assert!(owner.lines().all(|l| l == me.trim()), "{owner}");
    let out = e.home.path().join("first.json");
    e.ok(&["browser", "cookies", "export", ID, out.to_str().unwrap()]);
    let exported = std::fs::read_to_string(&out).unwrap();
    assert!(exported.contains("\"name\": \"early\""), "{exported}");
}

/// Out to a file only the person reads, cleared, back in with one more.
fn cookies_out_and_back(e: &Anclav) {
    let out = e.home.path().join("cookies.json");
    e.ok(&["browser", "cookies", "export", ID, out.to_str().unwrap()]);
    let mode = std::fs::metadata(&out).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let exported = std::fs::read_to_string(&out).unwrap();
    assert!(exported.contains("\"name\": \"site\""), "{exported}");
    e.ok(&["browser", "cookies", "clear", ID, "cookies"]);
    let empty = e.home.path().join("empty.txt");
    e.ok(&[
        "browser",
        "cookies",
        "export",
        ID,
        empty.to_str().unwrap(),
        "--netscape",
    ]);
    assert!(
        !std::fs::read_to_string(&empty).unwrap().contains("site"),
        "cleared"
    );
    e.ok(&["browser", "cookies", "import", ID, out.to_str().unwrap()]);
    let txt = e.home.path().join("more.txt");
    std::fs::write(&txt, "report.example\tFALSE\t/\tFALSE\t4102444800\tadded\tyes\n").unwrap();
    assert!(
        e.ok(&["browser", "cookies", "import", ID, txt.to_str().unwrap()])
            .contains("imported 1")
    );
}
