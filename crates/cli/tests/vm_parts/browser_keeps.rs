//! The profile's browser keeps what it holds, as a normal browser does (part
//! of the `vm` test binary): a site's cookie, local storage and `IndexedDB`, and
//! the open tabs, which it writes down when it quits (its window closed, the
//! machine stopped) and opens again. Every tab it brings back asks the site
//! anew: none is answered with what an earlier run of the browser was told.

use std::collections::BTreeSet;
use std::net::TcpStream;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use super::{Anclav, one_vm, support};

static SITE_PORT: AtomicU16 = AtomicU16::new(0);

fn to_site(_: &str, _: u16) -> std::io::Result<TcpStream> {
    TcpStream::connect(("127.0.0.1", SITE_PORT.load(Ordering::Relaxed)))
}

/// How many times a page load sends its report (the loop in [`PAGE`]), each a
/// POST of its own, all at once while the page loads. Firefox numbers a run's
/// POSTs from the second the run started and keys its cache by that number, so
/// a run started a few seconds after the last one meets that run's numbers
/// again; a tab it brings back takes a cached answer while it loads.
const REPORTS: usize = 20;

/// On keep.example: says what the site kept, then keeps it (a cookie for a
/// day, local storage, `IndexedDB`). Anywhere else: says where it is. Each load
/// says it [`REPORTS`] times at once, numbered, as from one load.
const PAGE: &str = r#"<!doctype html><title>t</title><script>
const load = Math.random();
const say = o => {
  for (let n = 0; n < 20; n++) {
    fetch("/report", {method: "POST", body: JSON.stringify({...o, load, n})});
  }
};
if (location.host !== "keep.example") {
  say({page: location.host});
} else {
  const open = indexedDB.open("db", 1);
  open.onerror = () => say({page: "keep", error: String(open.error)});
  open.onupgradeneeded = () => open.result.createObjectStore("s");
  open.onsuccess = () => {
    const db = open.result;
    const got = db.transaction("s").objectStore("s").get("k");
    got.onsuccess = () => {
      const kept = {page: "keep", cookie: document.cookie, ls: localStorage.getItem("k"), idb: got.result ?? null};
      document.cookie = "k=v; max-age=86400; path=/";
      localStorage.setItem("k", "v");
      db.transaction("s", "readwrite").objectStore("s").put("v", "k");
      say(kept);
    };
  };
}
</script>"#;

/// Once each of `pages` has a load all of whose reports reached the site after
/// its first `from`: a report of that load for each, in that order.
fn loaded(site: &support::Site, from: usize, pages: &[&str], when: &str) -> Vec<serde_json::Value> {
    let t = Instant::now();
    loop {
        let got: Vec<serde_json::Value> = site.posted.all()[from..]
            .iter()
            .map(|r| serde_json::from_str(r).unwrap())
            .collect();
        let whole = |page: &str| {
            got.iter()
                .filter(|r| r["page"] == page)
                .find(|r| {
                    let of_load = got.iter().filter(|o| o["load"] == r["load"]);
                    of_load
                        .filter_map(|o| o["n"].as_u64())
                        .collect::<BTreeSet<_>>()
                        .len()
                        == REPORTS
                })
                .cloned()
        };
        if let Some(all) = pages.iter().map(|p| whole(p)).collect::<Option<Vec<_>>>() {
            return all;
        }
        assert!(
            t.elapsed() < Duration::from_secs(60),
            "{when}: not every page of {pages:?} reached the site {REPORTS} times in one load: {got:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The session the browser wrote when it quit (`sessionstore.jsonlz4`, LZ4 with
/// Mozilla's header), read in the machine.
const SESSION: &str = r#"python3 -c '
import struct
d = open("/home/" + __import__("getpass").getuser() + "/.local/share/browser/sessionstore.jsonlz4", "rb").read()
assert d[:8] == b"mozLz40\0"
src, out, i = d[12:], bytearray(), 0
def more(n):
    global i
    while True:
        b = src[i]; i += 1; n += b
        if b != 255: return n
while i < len(src):
    t = src[i]; i += 1
    n = t >> 4
    if n == 15: n = more(n)
    out += src[i:i + n]; i += n
    if i >= len(src): break
    off = src[i] | src[i + 1] << 8; i += 2
    n = t & 15
    if n == 15: n = more(n)
    for _ in range(n + 4): out.append(out[-off])
print(out.decode())
'"#;

/// The browser quit as the person would: the session it wrote has both tabs.
fn both_tabs_kept(e: &Anclav, when: &str) -> String {
    let session = e.ok(&["ssh", "keep-test", SESSION]);
    for page in ["http://keep.example/", "http://other.example/"] {
        assert!(
            session.contains(page),
            "{when}: no {page} in the session: {session}"
        );
    }
    session
}

/// The browser opened again (`browser keep-test`, then `more`) right after it
/// quit: the tab it shows loads from the site, which finds what it kept. The
/// others it brings back load when chosen (restore on demand, which keeps its
/// memory low); `both_tabs_kept` shows they are there.
fn tabs_come_back(e: &Anclav, site: &support::Site, more: &[&str], when: &str) {
    let from = site.posted.all().len();
    e.ok(&[&["browser", "keep-test"], more].concat());
    let got = loaded(site, from, &["keep"], when);
    let kept = &got[0];
    assert_eq!(
        (&kept["cookie"], &kept["ls"], &kept["idb"]),
        (&"k=v".into(), &"v".into(), &"v".into()),
        "{when}: {kept}"
    );
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn the_browser_keeps_its_site_data_and_tabs_after_a_close_and_a_restart() {
    let _one = one_vm();
    let site = support::site(PAGE);
    SITE_PORT.store(site.port, Ordering::Relaxed);
    let proxy = support::socks5_to("keeper", "pw-keep", to_site);
    let e = Anclav::with_browser("Keep Test", "keep-test", &[]);
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-keep").unwrap();
    let exit = format!("socks5://keeper@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        "keep-test",
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    e.ok(&["start", "keep-test"]);

    e.ok(&["browser", "keep-test", "--url", "http://keep.example/"]);
    let first = loaded(&site, 0, &["keep"], "a new profile");
    assert_eq!(first[0]["cookie"], "", "a new profile keeps nothing: {first:?}");
    e.ok(&["browser", "keep-test", "--url", "http://other.example/"]);
    loaded(&site, 0, &["other.example"], "a second tab");
    // The site's writes are done (`IndexedDB`'s is asynchronous).
    std::thread::sleep(Duration::from_secs(1));

    e.ok(&["browser", "keep-test", "--close"]);
    let closed = both_tabs_kept(&e, "after the window closed");
    tabs_come_back(
        &e,
        &site,
        &["--url", "http://keep.example/"],
        "after the window closed",
    );

    e.ok(&["stop", "keep-test"]);
    e.ok(&["start", "keep-test"]);
    let stopped = both_tabs_kept(&e, "after the machine stopped");
    assert_ne!(stopped, closed, "the stop wrote the session anew (one more tab)");
    // Right after the machine's boot, with no page: the tabs alone.
    tabs_come_back(&e, &site, &[], "after the machine restarted");
    e.ok(&["browser", "keep-test", "--close"]);
    e.ok(&["stop", "keep-test"]);
}
