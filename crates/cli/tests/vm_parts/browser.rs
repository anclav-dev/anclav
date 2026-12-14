//! The profile's browser in a real machine (part of the `vm` test binary): it
//! starts, a page sees the profile's time zone, language and cores through the
//! profile's exit, nothing of it listens outside the machine, pages programs in
//! the machine ask for come to it (counted for the host, held while it starts), and
//! closing it leaves no process. Needs build/image with the browser layer (`run-builder.sh browser`).

use std::net::TcpStream;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use super::{Anclav, one_vm, support};

/// A browser job that hangs (`work` in the agent).
#[path = "browser_hangs.rs"]
mod hangs;

/// Every name leads here: the test's own web site behind the profile's proxy.
static SITE_PORT: AtomicU16 = AtomicU16::new(0);

fn to_site(_: &str, _: u16) -> std::io::Result<TcpStream> {
    TcpStream::connect(("127.0.0.1", SITE_PORT.load(Ordering::Relaxed)))
}

/// Tells the site what the browser shows of itself.
const PAGE: &str = r#"<!doctype html><title>t</title><script>
fetch("/report", {method: "POST", body: JSON.stringify({
  tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
  lang: navigator.language,
  cores: navigator.hardwareConcurrency,
  screen: screen.width + "x" + screen.height,
  webdriver: navigator.webdriver,
  dark: matchMedia("(prefers-color-scheme: dark)").matches,
})});
</script>"#;

fn wait_for_reports(site: &support::Site, n: usize) {
    let t = Instant::now();
    while site.posted.all().len() < n {
        assert!(t.elapsed() < Duration::from_secs(60), "page {n} never reported");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A number the machine last said of its browser: `opened` (pages programs in
/// the machine opened), `run` (which start of the browser it is).
fn said(e: &Anclav, what: &str) -> Option<u64> {
    let run = std::fs::read_dir(e.data().join("run"))
        .unwrap()
        .flatten()
        .next()?;
    let status: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(run.path().join("status.json")).ok()?).ok()?;
    status["browser"][what].as_u64()
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn the_browser_shows_the_profiles_device_through_its_exit_and_leaves_nothing() {
    let _one = one_vm();
    let site = support::site(PAGE);
    SITE_PORT.store(site.port, Ordering::Relaxed);
    let proxy = support::socks5_to("tester", "pw-browser", to_site);
    let e = Anclav::with_browser("Browser Test", "browser-test", &[]);
    e.ok(&[
        "set",
        "browser-test",
        "--timezone",
        "Europe/Berlin",
        "--locale",
        "de_DE.UTF-8",
        "--cores",
        "2",
    ]);
    let file = e.home.path().join("proxy-password");
    std::fs::write(&file, "pw-browser").unwrap();
    let exit = format!("socks5://tester@127.0.0.1:{}", proxy.port);
    e.ok(&[
        "set",
        "browser-test",
        "--exit",
        &exit,
        "--password-file",
        file.to_str().unwrap(),
    ]);
    e.ok(&["start", "browser-test"]);

    let t = Instant::now();
    e.ok(&["browser", "browser-test", "--url", "http://report.example/"]);
    let report = loop {
        if let Some(r) = site.posted.all().into_iter().next() {
            break r;
        }
        assert!(t.elapsed() < Duration::from_secs(120), "the page never reported");
        std::thread::sleep(Duration::from_millis(200));
    };
    eprintln!("first page reported after {:?}: {report}", t.elapsed());
    let v: serde_json::Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["tz"], "Europe/Berlin", "{report}");
    assert_eq!(v["lang"], "de-DE", "{report}");
    assert_eq!(v["cores"], 2, "{report}");
    assert_eq!(v["webdriver"], false, "{report}");
    assert_eq!(v["dark"], true, "dark by default: {report}");
    assert!(
        proxy.seen.all().iter().any(|s| s == "report.example:80"),
        "by name, through the exit"
    );

    // Nothing listens on a network, in the machine or on the host: in the
    // machine only sshd on loopback, which the vsock relay reaches.
    let listening = e.ok(&[
        "ssh",
        "browser-test",
        // The display server's socket shows under the name it bound in its namespace.
        "ss -Htln | grep -v ' 127.0.0.1:22 ' | wc -l; ss -Hxl | grep -c ' /run/view/screen '",
    ]);
    assert_eq!(
        listening.split_whitespace().collect::<Vec<_>>(),
        ["0", "1"],
        "{listening}"
    );
    let vmm = std::fs::read_dir(e.data().join("run"))
        .unwrap()
        .flatten()
        .find_map(|d| std::fs::read_to_string(d.path().join("vmm.pid")).ok())
        .unwrap();
    let lsof = std::process::Command::new("lsof")
        .args(["-nP", "-a", "-p", vmm.trim(), "-iTCP", "-sTCP:LISTEN"])
        .output()
        .unwrap();
    assert!(
        lsof.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&lsof.stdout)
    );

    // A second page in the running browser comes at once.
    let t = Instant::now();
    e.ok(&["browser", "browser-test", "--url", "http://second.example/"]);
    while site.posted.all().len() < 2 {
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "the second page never reported"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!("second page after {:?}", t.elapsed());

    pages_from_the_machine(&e, &site, &proxy);
    // The browser's own update and plugin calls are off.
    let own: Vec<String> = proxy
        .seen
        .all()
        .into_iter()
        .filter(|s| s.contains("mozilla") || s.contains("openh264"))
        .collect();
    assert!(own.is_empty(), "{own:?}");

    e.ok(&["browser", "browser-test", "--close"]);
    // Every process of the browser has its root in the browser's root.
    let left = e.ok(&[
        "ssh",
        "browser-test",
        "sudo -n find /proc -maxdepth 2 -name root -lname '/run/browser/root*' 2>/dev/null | wc -l",
    ]);
    assert_eq!(left.trim(), "0", "nothing of the browser stays");
    e.ok(&["stop", "browser-test"]);
}

/// Pages programs in the machine ask for: one comes to the running browser and the
/// host can tell a new one came (the app asks for attention on it); one
/// asked for while the browser starts waits until it takes pages, then shows (no
/// second browser on the same profile); closing a closed browser answers at once.
fn pages_from_the_machine(e: &Anclav, site: &support::Site, proxy: &support::Proxy) {
    e.ok(&["ssh", "browser-test", "xdg-open http://third.example/"]);
    wait_for_reports(site, 3);
    assert_eq!(said(e, "opened"), Some(1));
    assert_eq!(said(e, "run"), Some(1));

    e.ok(&["browser", "browser-test", "--close"]);
    let t = Instant::now();
    e.ok(&["browser", "browser-test", "--close"]);
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());

    let starting = {
        let (bin, home) = (e.bin.clone(), e.data());
        std::thread::spawn(move || {
            std::process::Command::new(bin)
                .args(["browser", "browser-test", "--url", "http://fourth.example/"])
                .env("ANCLAV_HOME", home)
                .env("ANCLAV_VAULT", "file")
                .output()
                .unwrap()
        })
    };
    // Once the browser's process is there, by its name (its start script names
    // it too; before that, the page would wait for
    // the app as a closed browser's does), while it may still be starting.
    e.ok(&[
        "ssh",
        "browser-test",
        "until pgrep -x camoufox >/dev/null; do sleep 0.05; done; \
         xdg-open http://fifth.example/",
    ]);
    assert!(starting.join().unwrap().status.success());
    // The fresh start also brings back the tabs of the one before, whose pages
    // report again: the waiting page is told by its own name.
    let t = Instant::now();
    while !proxy.seen.all().iter().any(|s| s == "fifth.example:80") {
        assert!(
            t.elapsed() < Duration::from_secs(60),
            "the waiting page was never shown; seen {:?}; the agent said:\n{}",
            proxy.seen.all(),
            e.ok(&[
                "ssh",
                "browser-test",
                "sudo -n journalctl -u guest-agent -o cat --no-pager"
            ])
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(said(e, "opened"), Some(2));
    // Opened right after the close: a fresh start, once the closing one ended,
    // never a page handed to the browser on its way out.
    assert_eq!(said(e, "run"), Some(2));
}
