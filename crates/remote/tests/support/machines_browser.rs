use anclav_app::BrowserRequest;
use anclav_domain::{AddonAnswer, AddonAsk, AddonId, ClearKind, Component, DataAnswer, DataAsk, FontSystem};
use anclav_vmm_protocol::VmSpec;

use super::*;

/// Fake VMM with a view socket and browser control RPC handlers.
fn fake_browser_vmm(run: PathBuf, seen: Arc<Mutex<Vec<String>>>) {
    std::thread::spawn(move || {
        let fifo = run.join("secrets");
        while !fifo.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut got = Vec::new();
        std::fs::File::open(&fifo).unwrap().read_to_end(&mut got).unwrap();

        let _ = std::fs::remove_file(run.join("view.sock"));
        let view = UnixListener::bind(run.join("view.sock")).unwrap();
        std::thread::spawn(move || {
            for mut c in view.incoming().flatten() {
                let _ = c.write_all(b"RFB 003.008\n");
            }
        });

        let control = UnixListener::bind(run.join("control.sock")).unwrap();
        for c in control.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(c.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            let req: ControlRequest = serde_json::from_str(&line).unwrap();
            let stopping = matches!(req, ControlRequest::Stop);
            let answer = match req {
                ControlRequest::Browser { command } => {
                    let v = serde_json::to_value(&command).unwrap();
                    let tag = match v.get("do").and_then(|a| a.as_str()) {
                        Some("open") => format!(
                            "open:font_disk={}",
                            v.get("font_disk")
                                .and_then(serde_json::Value::as_bool)
                                .unwrap_or(true)
                        ),
                        Some("close") => "close".into(),
                        other => format!("other:{other:?}"),
                    };
                    seen.lock().unwrap().push(tag);
                    ControlResponse::Status {
                        status: status(Phase::Ready),
                    }
                }
                ControlRequest::BrowserData { .. } => {
                    seen.lock().unwrap().push("data".into());
                    ControlResponse::BrowserData {
                        result: Ok(DataAnswer::Cleared),
                    }
                }
                ControlRequest::BrowserAddon { .. } => {
                    seen.lock().unwrap().push("addon".into());
                    ControlResponse::BrowserAddon {
                        result: Ok(AddonAnswer::Done),
                    }
                }
                ControlRequest::Stop => ControlResponse::Status {
                    status: status(Phase::Stopping),
                },
                _ => ControlResponse::Status {
                    status: status(Phase::Ready),
                },
            };
            let mut out = serde_json::to_vec(&answer).unwrap();
            out.push(b'\n');
            (&c).write_all(&out).unwrap();
            if stopping {
                std::fs::write(run.join("state"), "inactive\n").unwrap();
                let _ = std::fs::remove_file(run.join("control.sock"));
                let _ = std::fs::remove_file(run.join("view.sock"));
                return;
            }
        }
    });
}

struct MasterExit(Arc<SshRemote>, Server);

impl Drop for MasterExit {
    fn drop(&mut self) {
        let _ = self.0.call(&self.1, &["-O", "exit"]).command().output();
    }
}

fn assert_browser_spec(data: &Path) {
    let spec: VmSpec =
        serde_json::from_str(&std::fs::read_to_string(data.join("run/work/offered.json")).unwrap()).unwrap();
    assert_eq!(spec.disks.len(), 3, "root + system + browser_layer only");
    assert!(spec.disks[2].read_only, "browser_layer must be read-only");
    assert!(
        spec.disks[2].path.ends_with("images/img-1/browser.img"),
        "unexpected browser layer path: {}",
        spec.disks[2].path.display()
    );
    assert_eq!(
        std::fs::read(data.join("images/img-1/browser.img")).unwrap(),
        b"browser-layer"
    );
    assert!(
        spec.disks
            .iter()
            .all(|d| !d.path.to_string_lossy().contains("secret-fonts")),
        "host fonts must never be passed to a remote VMM"
    );
}

fn read_view_banner(socket: &Path) -> String {
    let stream = UnixStream::connect(socket).unwrap();
    let mut banner = String::new();
    BufReader::new(stream).read_line(&mut banner).unwrap();
    banner
}

/// A browser start as the app asks for it, with the person's macOS fonts.
fn open_request() -> BrowserRequest {
    BrowserRequest::Open {
        config: "{}".into(),
        prefs: String::new(),
        screen: (1280, 720),
        url: None,
        fonts: Some(FontSystem::MacOs),
        font_disk: false,
        udp: false,
        tab_discard_minutes: 0,
        agent_control: false,
    }
}

#[test]
fn remote_machine_forwards_view_socket_delegates_browser_rpcs_and_never_uploads_host_fonts() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let mut f = fixture();
    let _master_exit = MasterExit(f.remote.clone(), f.server.clone());
    let id = f.profile.id.clone();
    f.profile.components.set(Component::Browser, true);
    let local_images = f.dir.path().join("here/images-root");
    f.image.browser_layer = Some(file(&local_images, "img-1", "browser.img", b"browser-layer"));

    let disk = f.machines.ensure(&id, &f.image, 64).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    fake_browser_vmm(f.data.join("run/work"), seen.clone());

    let mut plan = BootPlan::new(
        BootMode::Run,
        &f.profile,
        Exit::None,
        &f.image,
        disk,
        "ssh-ed25519 AAAA".into(),
        "u",
    );
    // Deliberately populate host browser_fonts to verify RemoteMachines strips it.
    plan.browser_fonts = Some(PathBuf::from("/host/secret-fonts.img"));
    f.machines.start(&id, &plan).unwrap();

    // Verify browser_layer was uploaded read-only and host fonts were dropped.
    assert_browser_spec(&f.data);

    // Verify RFB/VNC view Unix socket is forwarded over SSH.
    assert_eq!(read_view_banner(&f.machines.view_socket(&id)), "RFB 003.008\n");

    // Fast-path status hits the already-forwarded control.sock with zero SSH helper calls.
    let calls_before = std::fs::read_to_string(f.data.join("calls.log")).unwrap();
    assert_eq!(
        running_reach(f.machines.status(&id).unwrap()),
        MachineReach::Connected
    );
    let calls_after_fast = std::fs::read_to_string(f.data.join("calls.log")).unwrap();
    assert_eq!(
        calls_after_fast, calls_before,
        "fast-path status must not invoke remote helper over SSH"
    );

    // Dropping the SSH master forces fallback to full read(), which restores view.sock.
    assert!(
        f.remote
            .call(&f.server, &["-O", "exit"])
            .command()
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        running_reach(f.machines.status(&id).unwrap()),
        MachineReach::Connected
    );
    let calls_after_fallback = std::fs::read_to_string(f.data.join("calls.log")).unwrap();
    assert!(
        calls_after_fallback.len() > calls_before.len(),
        "dropped master must fall back to remote helper"
    );
    assert_eq!(read_view_banner(&f.machines.view_socket(&id)), "RFB 003.008\n");

    // Verify browser, browser_data, and browser_addon delegate over the forwarded control socket.
    f.machines.browser(&id, &open_request()).unwrap();
    f.machines.browser(&id, &BrowserRequest::Close).unwrap();
    let data = f
        .machines
        .browser_data(
            &id,
            DataAsk::Clear {
                kinds: vec![ClearKind::Cache],
            },
        )
        .unwrap();
    assert_eq!(data, Ok(DataAnswer::Cleared));
    let addon = f
        .machines
        .browser_addon(
            &id,
            AddonAsk::Remove {
                id: AddonId::try_from("test-addon").unwrap(),
            },
        )
        .unwrap();
    assert_eq!(addon, Ok(AddonAnswer::Done));
    assert_eq!(
        *seen.lock().unwrap(),
        vec!["open:font_disk=false", "close", "data", "addon"]
    );

    // Stopping unlinks the forwarded view socket.
    f.machines.stop(&id, Duration::from_secs(10)).unwrap();
    assert!(
        !f.machines.view_socket(&id).exists(),
        "stop must unlink the forwarded view socket"
    );
}
