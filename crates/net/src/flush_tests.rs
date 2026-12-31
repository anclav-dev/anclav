use std::io::{self, ErrorKind, Read, Write};
use std::net::Ipv4Addr;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use smoltcp::wire::{
    ArpOperation, ArpPacket, ArpRepr, EthernetAddress, EthernetFrame, EthernetProtocol, EthernetRepr,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

use crate::device::{FLUSH_COMPACT_AT, encode, flush_nic, flush_with, read_some};
use crate::{Config, Entry, Exit, ExitPin, LocalRoutes, Network};

#[test]
fn flush_returns_write_zero_when_sink_accepts_zero_bytes() {
    let mut out = b"frame-bytes".to_vec();
    let mut out_at = 0;
    let err = flush_with(&mut out, &mut out_at, |_| Ok(0)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::WriteZero);
    assert_eq!(out_at, 0);
}

#[test]
fn flush_compacts_out_during_repeated_partial_writes_and_would_block() {
    let mut out = Vec::new();
    let mut out_at = 0;
    let mut expected = Vec::new();
    let mut written = Vec::new();

    // Push 20 KiB per tick, write 16 KiB then hit WouldBlock, for 64 ticks (1.28 MiB total).
    // Without compaction, `out.len()` would grow to 1.28 MiB even though only ~256 KiB is queued.
    let mut max_len = 0usize;
    for tick in 0u8..64 {
        let chunk = vec![tick; 20 * 1024];
        out.extend_from_slice(&chunk);
        expected.extend_from_slice(&chunk);

        let mut step = 0usize;
        flush_with(&mut out, &mut out_at, |buf| {
            if step == 0 {
                step += 1;
                let n = buf.len().min(16 * 1024);
                written.extend_from_slice(&buf[..n]);
                Ok(n)
            } else {
                Err(io::Error::from(ErrorKind::WouldBlock))
            }
        })
        .unwrap();
        max_len = max_len.max(out.len());
        // Consumed prefix must never accumulate past FLUSH_COMPACT_AT.
        assert!(out_at < FLUSH_COMPACT_AT, "out_at grew unbounded: {out_at}");
    }

    // Drain everything remaining.
    flush_with(&mut out, &mut out_at, |buf| {
        written.extend_from_slice(buf);
        Ok(buf.len())
    })
    .unwrap();

    assert_eq!(out.len(), 0);
    assert_eq!(out_at, 0);
    assert_eq!(written, expected);
    // Peak buffer stays well below total pushed bytes (64 * 20 KiB = 1280 KiB).
    assert!(
        max_len < 400 * 1024,
        "buffer was not compacted promptly: max_len={max_len}"
    );
}

#[test]
fn flush_compacts_when_half_of_small_buffer_is_consumed() {
    let mut out = vec![b'a'; 1000];
    let mut out_at = 0;
    let mut called = false;
    flush_with(&mut out, &mut out_at, |buf| {
        if called {
            Err(io::Error::from(ErrorKind::WouldBlock))
        } else {
            called = true;
            Ok(buf.len().min(500))
        }
    })
    .unwrap();
    assert_eq!(out_at, 0);
    assert_eq!(out.len(), 500);
}

#[tokio::test]
async fn flush_nic_writes_and_clears_buffer_on_unix_stream() {
    let (a, mut b) = UnixStream::pair().unwrap();
    let live_bytes = AtomicU64::new(0);
    let mut out = b"hello-nic".to_vec();
    let mut out_at = 0;
    flush_nic(&a, &mut out, &mut out_at, &live_bytes).unwrap();
    assert!(out.is_empty());
    assert_eq!(out_at, 0);
    assert_eq!(live_bytes.load(Ordering::Relaxed), 9);
    let mut got = [0u8; 9];
    b.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"hello-nic");
}

#[tokio::test]
async fn live_bytes_counts_nic_reads_and_writes() {
    let (host, mut guest) = UnixStream::pair().unwrap();
    let live_bytes = AtomicU64::new(0);

    let mut inbound = Vec::new();
    encode(&[0xAB; 60], &mut inbound);
    guest.write_all(&inbound).await.unwrap();
    host.readable().await.unwrap();

    let mut inbuf = Vec::new();
    assert!(read_some(&host, &mut inbuf, &live_bytes).unwrap());
    assert_eq!(inbuf, inbound);
    assert_eq!(live_bytes.load(Ordering::Relaxed), inbound.len() as u64);

    let mut out = Vec::new();
    encode(&[0xCD; 42], &mut out);
    let expected_written = out.len();
    let mut out_at = 0;
    flush_nic(&host, &mut out, &mut out_at, &live_bytes).unwrap();
    assert!(out.is_empty());
    assert_eq!(
        live_bytes.load(Ordering::Relaxed),
        (inbound.len() + expected_written) as u64
    );

    let mut received = vec![0u8; expected_written];
    guest.read_exact(&mut received).await.unwrap();

    drop(guest);
    host.readable().await.unwrap();
    assert!(!read_some(&host, &mut inbuf, &live_bytes).unwrap());
    assert_eq!(
        live_bytes.load(Ordering::Relaxed),
        (inbound.len() + expected_written) as u64
    );
}

#[test]
fn network_live_bytes_tracks_guest_frame_round_trip() {
    let (mut guest_end, host_end) = StdUnixStream::pair().unwrap();
    guest_end.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let guest_mac = [0x52, 0x54, 0, 1, 2, 3];
    let guest_ip = Ipv4Addr::new(10, 0, 2, 15);
    let gateway_ip = Ipv4Addr::new(10, 0, 2, 2);
    let cfg = Config {
        exit: Exit::None,
        entry: Entry::Direct,
        guest_mac,
        guest: guest_ip,
        prefix_len: 24,
        gateway: gateway_ip,
        dns: Ipv4Addr::new(10, 0, 2, 3),
        log: dir.path().join("net.log"),
        log_keep_days: 7,
        log_rotate_bytes: crate::ROTATE_AT,
        blocked: Vec::new(),
        local: LocalRoutes::default(),
        echo: None,
        exit_pin: ExitPin::Off,
        pin_check_interval: None,
        journal: None,
    };

    let net = Network::new(host_end, &cfg).unwrap();
    let live_bytes = net.live_bytes();
    assert_eq!(live_bytes.load(Ordering::Relaxed), 0);

    let handle = std::thread::spawn(move || net.run());

    let arp = ArpRepr::EthernetIpv4 {
        operation: ArpOperation::Request,
        source_hardware_addr: EthernetAddress(guest_mac),
        source_protocol_addr: guest_ip,
        target_hardware_addr: EthernetAddress([0; 6]),
        target_protocol_addr: gateway_ip,
    };
    let eth = EthernetRepr {
        src_addr: EthernetAddress(guest_mac),
        dst_addr: EthernetAddress([0xff; 6]),
        ethertype: EthernetProtocol::Arp,
    };
    let mut frame = vec![0u8; eth.buffer_len() + arp.buffer_len()];
    let mut eth_frame = EthernetFrame::new_unchecked(&mut frame);
    eth.emit(&mut eth_frame);
    arp.emit(&mut ArpPacket::new_unchecked(eth_frame.payload_mut()));

    let mut wire = Vec::new();
    encode(&frame, &mut wire);
    guest_end.write_all(&wire).unwrap();

    let mut len_buf = [0u8; 4];
    guest_end.read_exact(&mut len_buf).unwrap();
    let reply_len = u32::from_be_bytes(len_buf) as usize;
    assert!(reply_len > 0);
    let mut reply = vec![0u8; reply_len];
    guest_end.read_exact(&mut reply).unwrap();

    drop(guest_end);
    handle.join().unwrap().unwrap();

    let expected = (wire.len() + 4 + reply_len) as u64;
    assert_eq!(live_bytes.load(Ordering::Relaxed), expected);
}

#[test]
fn gateway_mac_is_locally_administered_unicast_and_avoids_qemu_and_guest() {
    let guest = EthernetAddress([0x02, 0xaa, 0xbb, 0xcc, 0xdd, 0xee]);
    for octet in 1u8..=40 {
        let gw = Ipv4Addr::new(10, 20, octet, 1);
        let mac = crate::stack::gateway_mac(gw, guest);
        assert_eq!(mac.0[0] & 0x03, 0x02, "locally-administered unicast: {mac:?}");
        assert!(
            !(mac.0[0] == 0x52 && matches!(mac.0[1], 0x54 | 0x55)),
            "never QEMU/libslirp OUI: {mac:?}"
        );
        assert_ne!(mac, guest);
        assert_eq!(mac, crate::stack::gateway_mac(gw, guest), "deterministic");
        // If the guest happened to have the derived MAC, gateway_mac flips the last bit.
        let collided = crate::stack::gateway_mac(gw, mac);
        assert_ne!(collided, mac);
        assert_eq!(collided.0[0] & 0x03, 0x02);
    }
}
