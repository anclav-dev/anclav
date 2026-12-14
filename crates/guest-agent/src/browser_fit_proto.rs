//! Pure-Rust X11 core protocol and EWMH wire helpers for keeping normal
//! browser windows fitted to the display server (zero `unsafe`, zero deps).
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by Linux display fit watcher and tests")
)]

pub const X11_DISPLAY_SOCKET: &str = "/tmp/.X11-unix/X1";
pub const ATOM_WM_TRANSIENT_FOR: u32 = 68;

pub const OP_CHANGE_WINDOW_ATTRIBUTES: u8 = 2;
pub const OP_GET_GEOMETRY: u8 = 14;
pub const OP_QUERY_TREE: u8 = 15;
pub const OP_INTERN_ATOM: u8 = 16;
pub const OP_GET_PROPERTY: u8 = 20;
pub const OP_SEND_EVENT: u8 = 25;

pub const PACKET_ERROR: u8 = 0;
pub const PACKET_REPLY: u8 = 1;
pub const EVENT_DESTROY_NOTIFY: u8 = 17;
pub const EVENT_MAP_NOTIFY: u8 = 19;
pub const EVENT_REPARENT_NOTIFY: u8 = 21;
pub const EVENT_CONFIGURE_NOTIFY: u8 = 22;
pub const EVENT_PROPERTY_NOTIFY: u8 = 28;
pub const EVENT_CLIENT_MESSAGE: u8 = 33;
pub const EVENT_GENERIC: u8 = 35;

pub const CW_EVENT_MASK: u32 = 1 << 11;
pub const MASK_STRUCTURE_NOTIFY: u32 = 1 << 17;
pub const MASK_SUBSTRUCTURE_NOTIFY: u32 = 1 << 19;
pub const MASK_SUBSTRUCTURE_REDIRECT: u32 = 1 << 20;
pub const MASK_PROPERTY_CHANGE: u32 = 1 << 22;

pub const NET_WM_STATE_REMOVE: u32 = 0;
pub const NET_WM_STATE_ADD: u32 = 1;
pub const EWMH_SOURCE_PAGER: u32 = 2;

pub const ATOM_SUPPORTING_WM_CHECK: &str = "_NET_SUPPORTING_WM_CHECK";
pub const ATOM_CLIENT_LIST: &str = "_NET_CLIENT_LIST";
pub const ATOM_WM_STATE: &str = "_NET_WM_STATE";
pub const ATOM_MAX_HORZ: &str = "_NET_WM_STATE_MAXIMIZED_HORZ";
pub const ATOM_MAX_VERT: &str = "_NET_WM_STATE_MAXIMIZED_VERT";
pub const ATOM_WINDOW_TYPE: &str = "_NET_WM_WINDOW_TYPE";
pub const ATOM_WINDOW_TYPE_NORMAL: &str = "_NET_WM_WINDOW_TYPE_NORMAL";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupInfo {
    pub root: u32,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Atoms {
    pub supporting_wm_check: u32,
    pub client_list: u32,
    pub wm_state: u32,
    pub max_horz: u32,
    pub max_vert: u32,
    pub window_type: u32,
    pub window_type_normal: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    DestroyNotify {
        window: u32,
    },
    MapNotify {
        window: u32,
        override_redirect: bool,
    },
    ReparentNotify {
        window: u32,
        parent: u32,
        override_redirect: bool,
    },
    ConfigureNotify {
        event: u32,
        window: u32,
        width: u16,
        height: u16,
        override_redirect: bool,
    },
    PropertyNotify {
        window: u32,
        atom: u32,
        deleted: bool,
    },
    Other,
}

/// Encodes an X11 little-endian (`'l'`, 11.0, no auth) connection setup request.
pub const fn encode_setup_request() -> [u8; 12] {
    [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// Parses the body after the 8-byte setup header of a successful X11 setup reply.
pub fn decode_setup_body(body: &[u8]) -> Option<SetupInfo> {
    if body.len() < 32 {
        return None;
    }
    let vendor_len = usize::from(read_u16(body, 16)?);
    let num_screens = usize::from(*body.get(20)?);
    let num_formats = usize::from(*body.get(21)?);
    if num_screens == 0 {
        return None;
    }
    let screen_off = 32usize
        .checked_add(align4(vendor_len))?
        .checked_add(num_formats.checked_mul(8)?)?;
    Some(SetupInfo {
        root: read_u32(body, screen_off)?,
        width: read_u16(body, screen_off.checked_add(20)?)?,
        height: read_u16(body, screen_off.checked_add(22)?)?,
    })
}

/// Encodes an `InternAtom` request (opcode 16).
pub fn encode_intern_atom(name: &str, only_if_exists: bool) -> Vec<u8> {
    let bytes = name.as_bytes();
    let padded = align4(bytes.len());
    let words = u16::try_from(2 + padded / 4).unwrap_or(u16::MAX);
    let name_len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    let mut buf = Vec::with_capacity(8 + padded);
    buf.push(OP_INTERN_ATOM);
    buf.push(u8::from(only_if_exists));
    buf.extend_from_slice(&words.to_le_bytes());
    buf.extend_from_slice(&name_len.to_le_bytes());
    buf.extend_from_slice(&[0, 0]);
    buf.extend_from_slice(bytes);
    buf.resize(8 + padded, 0);
    buf
}

pub fn decode_intern_atom_reply(reply: &[u8]) -> Option<u32> {
    (reply.first().copied() == Some(PACKET_REPLY))
        .then(|| read_u32(reply, 8))
        .flatten()
}

pub fn encode_select_events(window: u32, event_mask: u32) -> [u8; 16] {
    let mut buf = [0u8; 16];
    buf[0] = OP_CHANGE_WINDOW_ATTRIBUTES;
    put_u16(&mut buf, 2, 4);
    put_u32(&mut buf, 4, window);
    put_u32(&mut buf, 8, CW_EVENT_MASK);
    put_u32(&mut buf, 12, event_mask);
    buf
}

pub fn encode_get_property(window: u32, property: u32, long_length: u32) -> [u8; 24] {
    let mut buf = [0u8; 24];
    buf[0] = OP_GET_PROPERTY;
    put_u16(&mut buf, 2, 6);
    put_u32(&mut buf, 4, window);
    put_u32(&mut buf, 8, property);
    put_u32(&mut buf, 20, long_length);
    buf
}

pub fn decode_u32_property_reply(reply: &[u8]) -> Vec<u32> {
    if reply.first().copied() != Some(PACKET_REPLY) || reply.get(1).copied() != Some(32) {
        return Vec::new();
    }
    let Some(count) = read_u32(reply, 16).and_then(|n| usize::try_from(n).ok()) else {
        return Vec::new();
    };
    let Some(data) = reply.get(32..) else {
        return Vec::new();
    };
    let available = (data.len() / 4).min(count);
    (0..available).filter_map(|i| read_u32(data, i * 4)).collect()
}

pub fn encode_get_geometry(drawable: u32) -> [u8; 8] {
    let mut buf = [0u8; 8];
    buf[0] = OP_GET_GEOMETRY;
    put_u16(&mut buf, 2, 2);
    put_u32(&mut buf, 4, drawable);
    buf
}

pub fn decode_geometry_reply(reply: &[u8]) -> Option<Geometry> {
    if reply.first().copied() != Some(PACKET_REPLY) {
        return None;
    }
    Some(Geometry {
        x: i16::from_le_bytes(reply.get(12..14)?.try_into().ok()?),
        y: i16::from_le_bytes(reply.get(14..16)?.try_into().ok()?),
        width: read_u16(reply, 16)?,
        height: read_u16(reply, 18)?,
    })
}

pub fn encode_query_tree(window: u32) -> [u8; 8] {
    let mut buf = [0u8; 8];
    buf[0] = OP_QUERY_TREE;
    put_u16(&mut buf, 2, 2);
    put_u32(&mut buf, 4, window);
    buf
}

pub fn decode_query_tree_parent(reply: &[u8]) -> Option<(u32, u32)> {
    if reply.first().copied() != Some(PACKET_REPLY) {
        return None;
    }
    Some((read_u32(reply, 8)?, read_u32(reply, 12)?))
}

fn encode_wm_state_client_message(
    root: u32,
    window: u32,
    wm_state: u32,
    action: u32,
    max_horz: u32,
    max_vert: u32,
) -> [u8; 44] {
    let mut buf = [0u8; 44];
    buf[0] = OP_SEND_EVENT;
    put_u16(&mut buf, 2, 11);
    put_u32(&mut buf, 4, root);
    put_u32(&mut buf, 8, MASK_SUBSTRUCTURE_REDIRECT | MASK_SUBSTRUCTURE_NOTIFY);
    buf[12] = EVENT_CLIENT_MESSAGE;
    buf[13] = 32;
    put_u32(&mut buf, 16, window);
    put_u32(&mut buf, 20, wm_state);
    put_u32(&mut buf, 24, action);
    put_u32(&mut buf, 28, max_horz);
    put_u32(&mut buf, 32, max_vert);
    put_u32(&mut buf, 36, EWMH_SOURCE_PAGER);
    buf
}

/// Encodes a `SendEvent` (opcode 25) carrying an EWMH `_NET_WM_STATE`
/// `ClientMessage` asking the WM (source = pager) to remove `MAXIMIZED_HORZ`
/// and `MAXIMIZED_VERT` before re-maximizing after a desktop resize.
pub fn encode_unmaximize_client_message(
    root: u32,
    window: u32,
    wm_state: u32,
    max_horz: u32,
    max_vert: u32,
) -> [u8; 44] {
    encode_wm_state_client_message(root, window, wm_state, NET_WM_STATE_REMOVE, max_horz, max_vert)
}

/// Encodes a `SendEvent` (opcode 25) carrying an EWMH `_NET_WM_STATE`
/// `ClientMessage` asking the WM (source = pager) to add `MAXIMIZED_HORZ`
/// and `MAXIMIZED_VERT`.
pub fn encode_maximize_client_message(
    root: u32,
    window: u32,
    wm_state: u32,
    max_horz: u32,
    max_vert: u32,
) -> [u8; 44] {
    encode_wm_state_client_message(root, window, wm_state, NET_WM_STATE_ADD, max_horz, max_vert)
}

pub fn decode_event(packet: &[u8; 32]) -> Event {
    match packet[0] & 0x7f {
        EVENT_DESTROY_NOTIFY => Event::DestroyNotify {
            window: read_u32_arr(packet, 8),
        },
        EVENT_MAP_NOTIFY => Event::MapNotify {
            window: read_u32_arr(packet, 8),
            override_redirect: packet[12] != 0,
        },
        EVENT_REPARENT_NOTIFY => Event::ReparentNotify {
            window: read_u32_arr(packet, 8),
            parent: read_u32_arr(packet, 12),
            override_redirect: packet[20] != 0,
        },
        EVENT_CONFIGURE_NOTIFY => Event::ConfigureNotify {
            event: read_u32_arr(packet, 4),
            window: read_u32_arr(packet, 8),
            width: read_u16_arr(packet, 20),
            height: read_u16_arr(packet, 22),
            override_redirect: packet[26] != 0,
        },
        EVENT_PROPERTY_NOTIFY => Event::PropertyNotify {
            window: read_u32_arr(packet, 4),
            atom: read_u32_arr(packet, 8),
            deleted: packet[16] != 0,
        },
        _ => Event::Other,
    }
}

/// Only manage non-transient windows whose primary `_NET_WM_WINDOW_TYPE` is
/// missing/empty or `_NET_WM_WINDOW_TYPE_NORMAL` (never dialogs, popups,
/// menus, or utilities that list `NORMAL` only as a fallback).
pub fn is_normal_window(types: &[u32], normal_atom: u32, transient_for: &[u32]) -> bool {
    !transient_for.iter().any(|&w| w != 0) && (types.is_empty() || types.first() == Some(&normal_atom))
}

/// Whether a normal window needs an EWMH maximize request: either missing
/// `MAXIMIZED_HORZ`/`MAXIMIZED_VERT` or its size (or its WM frame) != root.
pub fn needs_maximize(
    state_atoms: &[u32],
    max_horz: u32,
    max_vert: u32,
    win_size: (u16, u16),
    frame_size: Option<(u16, u16)>,
    root_size: (u16, u16),
) -> bool {
    if root_size.0 == 0 || root_size.1 == 0 {
        return false;
    }
    let has_both = state_atoms.contains(&max_horz) && state_atoms.contains(&max_vert);
    !has_both || win_size != root_size || frame_size.is_some_and(|f| f != root_size)
}

pub fn packet_seq(packet: &[u8; 32]) -> u16 {
    read_u16_arr(packet, 2)
}

pub fn packet_extra_bytes(packet: &[u8; 32]) -> usize {
    let code = packet[0] & 0x7f;
    if code == PACKET_REPLY || code == EVENT_GENERIC {
        usize::try_from(read_u32_arr(packet, 4))
            .unwrap_or(0)
            .saturating_mul(4)
    } else {
        0
    }
}

const fn align4(len: usize) -> usize {
    (len + 3) & !3
}

fn read_u16(buf: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(buf.get(off..off + 2)?.try_into().ok()?))
}

fn read_u32(buf: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?))
}

fn read_u16_arr(buf: &[u8; 32], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn read_u32_arr(buf: &[u8; 32], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn put_u16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}
