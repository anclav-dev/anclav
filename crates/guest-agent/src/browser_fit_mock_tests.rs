//! The watcher against a scripted X11 server: a session-store restore and a root
//! resize, answered only for the normal window; the dialog window told as open,
//! then as closed.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread;

use super::*;
use crate::browser_fit_proto::{
    ATOM_WM_TRANSIENT_FOR, EVENT_CONFIGURE_NOTIFY, EVENT_DESTROY_NOTIFY, EVENT_PROPERTY_NOTIFY,
};

const MOCK_ROOT: u32 = 0x100;
const MOCK_NORMAL_WIN: u32 = 0x2000;
const MOCK_DIALOG_WIN: u32 = 0x3000;
const MOCK_ATOM_DIALOG: u32 = 307;

struct MockServerState {
    atom_ids: BTreeMap<&'static str, u32>,
    root_size: (u16, u16),
    normal_maximized: bool,
    normal_size: (u16, u16),
    sent_restore_event: bool,
    sent_actions: Vec<(u32, u32)>,
}

fn handle_mock_x11_request(
    server: &mut UnixStream,
    seq: u16,
    opcode: u8,
    rest: &[u8],
    state: &mut MockServerState,
) {
    match opcode {
        OP_INTERN_ATOM => {
            let nlen = usize::from(u16::from_le_bytes([rest[0], rest[1]]));
            let name = std::str::from_utf8(&rest[4..4 + nlen]).unwrap();
            let atom = *state.atom_ids.get(name).unwrap_or(&999);
            server.write_all(&build_intern_reply(seq, atom)).unwrap();
        }
        OP_CHANGE_WINDOW_ATTRIBUTES => {}
        OP_GET_GEOMETRY => {
            let drawable = u32_le(&rest[0..4]);
            let (width, height) = match drawable {
                MOCK_NORMAL_WIN => state.normal_size,
                MOCK_DIALOG_WIN => (400, 300),
                _ => state.root_size,
            };
            server
                .write_all(&build_geometry_reply(seq, MOCK_ROOT, 0, 0, width, height))
                .unwrap();
        }
        OP_QUERY_TREE => {
            server
                .write_all(&build_query_tree_reply(seq, MOCK_ROOT, MOCK_ROOT))
                .unwrap();
        }
        OP_GET_PROPERTY => {
            let win = u32_le(&rest[0..4]);
            let prop = u32_le(&rest[4..8]);
            let vals: Vec<u32> = match (win, prop) {
                (MOCK_ROOT, 301) => vec![MOCK_NORMAL_WIN, MOCK_DIALOG_WIN],
                (MOCK_NORMAL_WIN, 305) => vec![306],
                (MOCK_DIALOG_WIN, 305) => vec![MOCK_ATOM_DIALOG],
                (MOCK_NORMAL_WIN, 302) if state.normal_maximized => vec![303, 304],
                _ => vec![],
            };
            server.write_all(&build_u32_prop_reply(seq, &vals)).unwrap();
            if !state.sent_restore_event && win == MOCK_DIALOG_WIN && prop == ATOM_WM_TRANSIENT_FOR {
                state.sent_restore_event = true;
                state.normal_maximized = false;
                state.normal_size = (1050, 650);
                let mut ev = [0u8; 32];
                ev[0] = EVENT_PROPERTY_NOTIFY;
                ev[4..8].copy_from_slice(&MOCK_NORMAL_WIN.to_le_bytes());
                ev[8..12].copy_from_slice(&302u32.to_le_bytes());
                server.write_all(&ev).unwrap();
                server
                    .write_all(&build_configure_event(MOCK_NORMAL_WIN, 1050, 650))
                    .unwrap();
            }
        }
        OP_SEND_EVENT => {
            assert_eq!(u32_le(&rest[0..4]), MOCK_ROOT);
            assert_eq!((rest[8], rest[9]), (EVENT_CLIENT_MESSAGE, 32));
            let target = u32_le(&rest[12..16]);
            let action = u32_le(&rest[20..24]);
            assert_eq!(
                (
                    u32_le(&rest[24..28]),
                    u32_le(&rest[28..32]),
                    u32_le(&rest[32..36])
                ),
                (303, 304, 2)
            );
            state.sent_actions.push((target, action));
        }
        other => assert_eq!(other, OP_SEND_EVENT, "unexpected opcode"),
    }
}

#[test]
fn mock_x11_sessionstore_restore_triggers_maximize_only_for_normal_window() {
    let (client_sock, mut server_sock) = UnixStream::pair().expect("unix socket pair");
    let told = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&told);
    let watcher = thread::spawn(move || {
        run_on_stream(
            client_sock,
            Box::new(move |open| notes.lock().unwrap().push(open)),
        )
    });

    let mut setup_req = [0u8; 12];
    server_sock.read_exact(&mut setup_req).unwrap();
    assert_eq!(setup_req, encode_setup_request());
    let body = build_setup_body(MOCK_ROOT, 1600, 950, b"MockX", 1);
    let mut head = [0u8; 8];
    head[0] = 1;
    head[2..4].copy_from_slice(&11u16.to_le_bytes());
    head[6..8].copy_from_slice(&u16::try_from(body.len() / 4).unwrap().to_le_bytes());
    server_sock.write_all(&head).unwrap();
    server_sock.write_all(&body).unwrap();

    let mut state = MockServerState {
        atom_ids: [
            (ATOM_SUPPORTING_WM_CHECK, 300),
            (ATOM_CLIENT_LIST, 301),
            (ATOM_WM_STATE, 302),
            (ATOM_MAX_HORZ, 303),
            (ATOM_MAX_VERT, 304),
            (ATOM_WINDOW_TYPE, 305),
            (ATOM_WINDOW_TYPE_NORMAL, 306),
        ]
        .into_iter()
        .collect(),
        root_size: (1600, 950),
        normal_maximized: true,
        normal_size: (1600, 950),
        sent_restore_event: false,
        sent_actions: Vec::new(),
    };
    let mut seq: u16 = 0;
    server_sock
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    pump_until_actions(&mut server_sock, &mut seq, &mut state, 1);
    assert_eq!(state.sent_actions, vec![(MOCK_NORMAL_WIN, NET_WM_STATE_ADD)]);

    // Simulate Xvnc shrinking root to 1024x755 while the client is still marked maximized at 1600x950.
    state.root_size = (1024, 755);
    state.normal_maximized = true;
    state.normal_size = (1600, 950);
    state.sent_actions.clear();
    server_sock
        .write_all(&build_configure_event(MOCK_ROOT, 1024, 755))
        .unwrap();
    pump_until_actions(&mut server_sock, &mut seq, &mut state, 2);
    assert_eq!(
        state.sent_actions,
        vec![
            (MOCK_NORMAL_WIN, NET_WM_STATE_REMOVE),
            (MOCK_NORMAL_WIN, NET_WM_STATE_ADD)
        ]
    );
    // The dialog closes: the watcher says so once, after it said it opened.
    let mut destroyed = [0u8; 32];
    destroyed[0] = EVENT_DESTROY_NOTIFY;
    destroyed[8..12].copy_from_slice(&MOCK_DIALOG_WIN.to_le_bytes());
    server_sock.write_all(&destroyed).unwrap();
    // Answered until it was heard, closed only then (macOS refuses socket
    // options on a closed pair).
    server_sock
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    let since = Instant::now();
    while told.lock().unwrap().len() < 2 {
        assert!(
            since.elapsed() < Duration::from_secs(3),
            "{:?}",
            told.lock().unwrap()
        );
        let mut req_head = [0u8; 4];
        if server_sock.read_exact(&mut req_head).is_ok() {
            seq = seq.wrapping_add(1);
            let words = usize::from(u16::from_le_bytes([req_head[2], req_head[3]]));
            let mut rest = vec![0u8; words * 4 - 4];
            server_sock.read_exact(&mut rest).unwrap();
            handle_mock_x11_request(&mut server_sock, seq, req_head[0], &rest, &mut state);
        }
    }
    drop(server_sock);
    watcher.join().unwrap().expect("clean EOF exit");
    assert_eq!(*told.lock().unwrap(), [true, false]);
}

fn pump_until_actions(server: &mut UnixStream, seq: &mut u16, state: &mut MockServerState, want: usize) {
    while state.sent_actions.len() < want {
        let mut req_head = [0u8; 4];
        server.read_exact(&mut req_head).unwrap();
        *seq = seq.wrapping_add(1);
        let words = usize::from(u16::from_le_bytes([req_head[2], req_head[3]]));
        let mut rest = vec![0u8; words * 4 - 4];
        server.read_exact(&mut rest).unwrap();
        handle_mock_x11_request(server, *seq, req_head[0], &rest, state);
    }
}

fn build_configure_event(win: u32, width: u16, height: u16) -> [u8; 32] {
    let mut ev = [0u8; 32];
    ev[0] = EVENT_CONFIGURE_NOTIFY;
    ev[4..8].copy_from_slice(&win.to_le_bytes());
    ev[8..12].copy_from_slice(&win.to_le_bytes());
    ev[20..22].copy_from_slice(&width.to_le_bytes());
    ev[22..24].copy_from_slice(&height.to_le_bytes());
    ev
}
