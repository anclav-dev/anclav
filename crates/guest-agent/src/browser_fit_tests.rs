use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::thread;

use super::*;
use crate::browser_fit_proto::{
    ATOM_CLIENT_LIST, ATOM_MAX_HORZ, ATOM_MAX_VERT, ATOM_SUPPORTING_WM_CHECK, ATOM_WINDOW_TYPE,
    ATOM_WINDOW_TYPE_NORMAL, ATOM_WM_STATE, ATOM_WM_TRANSIENT_FOR, CW_EVENT_MASK, EVENT_CLIENT_MESSAGE,
    EVENT_CONFIGURE_NOTIFY, EVENT_PROPERTY_NOTIFY, EWMH_SOURCE_PAGER, Geometry, MASK_PROPERTY_CHANGE,
    MASK_STRUCTURE_NOTIFY, MASK_SUBSTRUCTURE_NOTIFY, MASK_SUBSTRUCTURE_REDIRECT, NET_WM_STATE_ADD,
    NET_WM_STATE_REMOVE, OP_CHANGE_WINDOW_ATTRIBUTES, OP_GET_GEOMETRY, OP_GET_PROPERTY, OP_INTERN_ATOM,
    OP_QUERY_TREE, OP_SEND_EVENT, PACKET_REPLY, SetupInfo, decode_event, decode_geometry_reply,
    decode_intern_atom_reply, decode_query_tree_parent, decode_setup_body, decode_u32_property_reply,
    encode_get_geometry, encode_get_property, encode_intern_atom, encode_maximize_client_message,
    encode_query_tree, encode_select_events, encode_setup_request, encode_unmaximize_client_message,
    is_normal_window, needs_maximize,
};

#[test]
fn setup_request_and_response_parse_root_and_initial_geometry() {
    let req = encode_setup_request();
    assert_eq!(req, [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

    let body = build_setup_body(0x0000_0123, 1600, 950, b"TigerVNC", 2);
    let info = decode_setup_body(&body).expect("valid setup body");
    assert_eq!(
        info,
        SetupInfo {
            root: 0x0000_0123,
            width: 1600,
            height: 950
        }
    );
    assert_eq!(decode_setup_body(&body[..16]), None);
}

fn u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes(b.try_into().unwrap())
}

fn u16_le(b: &[u8]) -> u16 {
    u16::from_le_bytes(b.try_into().unwrap())
}

#[test]
fn request_encoders_and_reply_decoders_match_x11_wire_format() {
    let intern = encode_intern_atom("_NET_WM_STATE", false);
    assert_eq!(intern[0], OP_INTERN_ATOM);
    assert_eq!(intern[1], 0);
    // 13 bytes -> aligned to 16 bytes -> 2 + 4 = 6 words = 24 bytes.
    assert_eq!(intern.len(), 24);
    assert_eq!(u16::from_le_bytes([intern[2], intern[3]]), 6);
    assert_eq!(u16::from_le_bytes([intern[4], intern[5]]), 13);
    assert_eq!(&intern[8..21], b"_NET_WM_STATE");
    assert_eq!(&intern[21..24], &[0, 0, 0]);

    let intern_reply = build_intern_reply(1, 317);
    assert_eq!(decode_intern_atom_reply(&intern_reply), Some(317));

    let select = encode_select_events(0x42, MASK_PROPERTY_CHANGE | MASK_STRUCTURE_NOTIFY);
    assert_eq!(select[0], OP_CHANGE_WINDOW_ATTRIBUTES);
    assert_eq!(u16_le(&select[2..4]), 4);
    assert_eq!(u32_le(&select[4..8]), 0x42);
    assert_eq!(u32_le(&select[8..12]), CW_EVENT_MASK);
    assert_eq!(
        u32_le(&select[12..16]),
        MASK_PROPERTY_CHANGE | MASK_STRUCTURE_NOTIFY
    );

    let prop_req = encode_get_property(0x99, 317, 1024);
    assert_eq!(prop_req[0], OP_GET_PROPERTY);
    assert_eq!(u16_le(&prop_req[2..4]), 6);
    assert_eq!(u32_le(&prop_req[4..8]), 0x99);
    assert_eq!(u32_le(&prop_req[8..12]), 317);
    assert_eq!(u32_le(&prop_req[20..24]), 1024);

    let prop_reply = build_u32_prop_reply(2, &[0x1001, 0x1002]);
    assert_eq!(decode_u32_property_reply(&prop_reply), vec![0x1001, 0x1002]);

    let geom_req = encode_get_geometry(0x1001);
    assert_eq!(geom_req[0], OP_GET_GEOMETRY);
    let geom_reply = build_geometry_reply(3, 0x123, 0, 0, 1050, 650);
    assert_eq!(
        decode_geometry_reply(&geom_reply),
        Some(Geometry {
            x: 0,
            y: 0,
            width: 1050,
            height: 650
        })
    );

    let tree_req = encode_query_tree(0x1001);
    assert_eq!(tree_req[0], OP_QUERY_TREE);
    let tree_reply = build_query_tree_reply(4, 0x123, 0x2001);
    assert_eq!(decode_query_tree_parent(&tree_reply), Some((0x123, 0x2001)));
}

#[test]
fn maximize_client_message_encodes_exact_ewmh_pager_payload() {
    let msg = encode_maximize_client_message(0x100, 0x2000, 303, 304, 305);
    assert_eq!((msg[0], msg[1], u16_le(&msg[2..4])), (OP_SEND_EVENT, 0, 11));
    assert_eq!(u32_le(&msg[4..8]), 0x100);
    assert_eq!(
        u32_le(&msg[8..12]),
        MASK_SUBSTRUCTURE_REDIRECT | MASK_SUBSTRUCTURE_NOTIFY
    );
    assert_eq!((msg[12], msg[13]), (EVENT_CLIENT_MESSAGE, 32));
    assert_eq!(u32_le(&msg[16..20]), 0x2000);
    assert_eq!(u32_le(&msg[20..24]), 303);
    assert_eq!(u32_le(&msg[24..28]), NET_WM_STATE_ADD);
    assert_eq!(u32_le(&msg[28..32]), 304);
    assert_eq!(u32_le(&msg[32..36]), 305);
    assert_eq!(u32_le(&msg[36..40]), EWMH_SOURCE_PAGER);
    assert_eq!(u32_le(&msg[40..44]), 0);

    let unmax = encode_unmaximize_client_message(0x100, 0x2000, 303, 304, 305);
    assert_eq!(u32_le(&unmax[24..28]), NET_WM_STATE_REMOVE);
    assert_eq!((&unmax[..24], &unmax[28..]), (&msg[..24], &msg[28..]));
}

#[test]
fn normal_vs_dialog_window_filtering_and_non_maximized_detection() {
    const NORMAL: u32 = 400;
    const DIALOG: u32 = 401;
    const POPUP: u32 = 402;
    const MAX_H: u32 = 500;
    const MAX_V: u32 = 501;

    // Missing/empty type or primary NORMAL without transient_for => managed.
    assert!(is_normal_window(&[], NORMAL, &[]));
    assert!(is_normal_window(&[NORMAL], NORMAL, &[]));
    assert!(is_normal_window(&[NORMAL, DIALOG], NORMAL, &[]));
    // Dialog, popup, menu, tooltip, splash, [DIALOG, NORMAL] fallback, or transient_for => NEVER touched.
    assert!(!is_normal_window(&[DIALOG, NORMAL], NORMAL, &[]));
    assert!(!is_normal_window(&[DIALOG], NORMAL, &[]));
    assert!(!is_normal_window(&[POPUP], NORMAL, &[]));
    assert!(!is_normal_window(&[], NORMAL, &[0x2000]));
    assert!(!is_normal_window(&[NORMAL], NORMAL, &[0x2000]));

    let root = (1600, 950);
    assert!(!needs_maximize(
        &[MAX_H, MAX_V],
        MAX_H,
        MAX_V,
        root,
        Some(root),
        root
    ));
    assert!(needs_maximize(
        &[],
        MAX_H,
        MAX_V,
        (1050, 650),
        Some((1050, 650)),
        root
    ));
    assert!(needs_maximize(&[MAX_H], MAX_H, MAX_V, root, None, root));
    assert!(needs_maximize(
        &[MAX_H, MAX_V],
        MAX_H,
        MAX_V,
        (1050, 650),
        Some(root),
        root
    ));
    assert!(needs_maximize(
        &[MAX_H, MAX_V],
        MAX_H,
        MAX_V,
        root,
        Some((1050, 650)),
        root
    ));
}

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
    let watcher = thread::spawn(move || run_on_stream(client_sock));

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
    drop(server_sock);
    watcher.join().unwrap().expect("clean EOF exit");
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

#[test]
fn privacy_names_are_neutral() {
    for text in [
        FIT_DISPLAY_ARG,
        X11_DISPLAY_SOCKET,
        ATOM_SUPPORTING_WM_CHECK,
        ATOM_CLIENT_LIST,
        ATOM_WM_STATE,
        ATOM_MAX_HORZ,
        ATOM_MAX_VERT,
        ATOM_WINDOW_TYPE,
        ATOM_WINDOW_TYPE_NORMAL,
    ] {
        let lower = text.to_lowercase();
        assert!(!lower.contains("enclave") && !lower.contains("anclav"));
    }
    assert_eq!(decode_event(&[0u8; 32]), Event::Other);
}

fn build_setup_body(root: u32, w: u16, h: u16, vendor: &[u8], formats: u8) -> Vec<u8> {
    let aligned_v = (vendor.len() + 3) & !3;
    let mut body = vec![0u8; 32 + aligned_v + usize::from(formats) * 8 + 40];
    body[16..18].copy_from_slice(&u16::try_from(vendor.len()).unwrap().to_le_bytes());
    body[20] = 1; // 1 screen
    body[21] = formats;
    body[32..32 + vendor.len()].copy_from_slice(vendor);
    let screen = 32 + aligned_v + usize::from(formats) * 8;
    body[screen..screen + 4].copy_from_slice(&root.to_le_bytes());
    body[screen + 20..screen + 22].copy_from_slice(&w.to_le_bytes());
    body[screen + 22..screen + 24].copy_from_slice(&h.to_le_bytes());
    body
}

fn build_intern_reply(seq: u16, atom: u32) -> [u8; 32] {
    let mut r = [0u8; 32];
    r[0] = PACKET_REPLY;
    r[2..4].copy_from_slice(&seq.to_le_bytes());
    r[8..12].copy_from_slice(&atom.to_le_bytes());
    r
}

fn build_u32_prop_reply(seq: u16, vals: &[u32]) -> Vec<u8> {
    let mut r = vec![0u8; 32 + vals.len() * 4];
    r[0] = PACKET_REPLY;
    r[1] = if vals.is_empty() { 0 } else { 32 };
    r[2..4].copy_from_slice(&seq.to_le_bytes());
    r[4..8].copy_from_slice(&u32::try_from(vals.len()).unwrap().to_le_bytes());
    r[16..20].copy_from_slice(&u32::try_from(vals.len()).unwrap().to_le_bytes());
    for (i, &v) in vals.iter().enumerate() {
        r[32 + i * 4..36 + i * 4].copy_from_slice(&v.to_le_bytes());
    }
    r
}

fn build_geometry_reply(seq: u16, root: u32, x: i16, y: i16, width: u16, height: u16) -> [u8; 32] {
    let mut reply = [0u8; 32];
    reply[0] = PACKET_REPLY;
    reply[1] = 24;
    reply[2..4].copy_from_slice(&seq.to_le_bytes());
    reply[8..12].copy_from_slice(&root.to_le_bytes());
    reply[12..14].copy_from_slice(&x.to_le_bytes());
    reply[14..16].copy_from_slice(&y.to_le_bytes());
    reply[16..18].copy_from_slice(&width.to_le_bytes());
    reply[18..20].copy_from_slice(&height.to_le_bytes());
    reply
}

fn build_query_tree_reply(seq: u16, root: u32, parent: u32) -> [u8; 32] {
    let mut r = [0u8; 32];
    r[0] = PACKET_REPLY;
    r[2..4].copy_from_slice(&seq.to_le_bytes());
    r[8..12].copy_from_slice(&root.to_le_bytes());
    r[12..16].copy_from_slice(&parent.to_le_bytes());
    r
}
