//! The browser tells the app its open tabs (ADR 0009, «Its tabs»), part of
//! the `vm` test binary: their titles and addresses as they change, the icon
//! it shows for each (its own, never fetched again), which one is shown, and
//! none once it is closed.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use super::{Anclav, one_vm, support};

static SITE_PORT: AtomicU16 = AtomicU16::new(0);

fn to_site(_: &str, _: u16) -> std::io::Result<TcpStream> {
    TcpStream::connect(("127.0.0.1", SITE_PORT.load(Ordering::Relaxed)))
}

/// A 1×1 picture, the icon of both pages.
const ICON: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// A page titled after its host: one.example gives its icon inline, any
/// other host as an address on the site (as most sites do).
const PAGE: &str = r#"<!doctype html><title>t</title><script>
const link = document.createElement("link");
link.rel = "icon";
link.href = location.host === "one.example" ? "data:image/png;base64,ICON" : "/icon.png";
document.head.append(link);
document.title = "Tab " + location.host;
</script>"#;

/// The site: [`PAGE`], and the icon at `/icon.png`.
fn site() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let page = PAGE.replace("ICON", ICON);
    std::thread::spawn(move || {
        for mut conn in listener.incoming().flatten() {
            let mut request = String::new();
            let mut r = BufReader::new(conn.try_clone().unwrap());
            let _ = r.read_line(&mut request);
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let (kind, body) = if request.starts_with("GET /icon.png") {
                use base64::Engine;
                let png = base64::engine::general_purpose::STANDARD.decode(ICON).unwrap();
                ("image/png", png)
            } else {
                ("text/html", page.clone().into_bytes())
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = conn
                .write_all(head.as_bytes())
                .and_then(|()| conn.write_all(&body));
        }
    });
    port
}

fn tabs(e: &Anclav) -> serde_json::Value {
    serde_json::from_str(&e.ok(&["browser", "tabs", "tabs-test"])).unwrap()
}

/// The tabs once `done` holds of them, within a minute.
fn until(e: &Anclav, what: &str, done: impl Fn(&[serde_json::Value]) -> bool) -> Vec<serde_json::Value> {
    let t = Instant::now();
    loop {
        let got = tabs(e)["tabs"].as_array().cloned().unwrap_or_default();
        if done(&got) {
            return got;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "{what}: {got:?}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn titled<'a>(tabs: &'a [serde_json::Value], title: &str) -> Option<&'a serde_json::Value> {
    tabs.iter().find(|t| t["title"] == title)
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn the_browser_tells_its_open_tabs_with_their_own_icons_and_none_once_closed() {
    let _one = one_vm();
    SITE_PORT.store(site(), Ordering::Relaxed);
    let proxy = support::socks5_to("tabber", "pw-tabs", to_site);
    let e = Anclav::with_browser("Tabs Test", "tabs-test", &[]);
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-tabs").unwrap();
    let exit = format!("socks5://tabber@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        "tabs-test",
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    e.ok(&["start", "tabs-test"]);
    assert_eq!(tabs(&e)["tabs"], serde_json::json!([]), "no browser yet: no tabs");

    e.ok(&["browser", "tabs-test", "--url", "http://one.example/"]);
    e.ok(&["browser", "tabs-test", "--url", "http://two.example/"]);
    let iconed = |t: Option<&serde_json::Value>| t.is_some_and(|t| t["icon"].is_string());
    let got = until(&e, "both pages as tabs with their icons", |t| {
        iconed(titled(t, "Tab one.example")) && iconed(titled(t, "Tab two.example"))
    });
    let two = titled(&got, "Tab two.example").unwrap();
    assert_eq!(two["url"], "http://two.example/");
    for title in ["Tab one.example", "Tab two.example"] {
        let icon = titled(&got, title).unwrap()["icon"].as_str().unwrap();
        assert!(
            icon.starts_with("data:image/"),
            "{title}: the icon the browser shows, never an address: {icon}"
        );
    }
    assert_eq!(
        got.iter().filter(|t| t["active"] == true).count(),
        1,
        "one tab is shown: {got:?}"
    );

    e.ok(&["browser", "tabs-test", "--close"]);
    until(&e, "a closed browser", <[serde_json::Value]>::is_empty);
    e.ok(&["stop", "tabs-test"]);
}
