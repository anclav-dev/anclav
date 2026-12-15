use std::io::{self, ErrorKind};

use super::{FLUSH_COMPACT_AT, flush_nic, flush_with};
use tokio::io::AsyncReadExt;
use tokio::net::UnixStream;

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
    let mut out = b"hello-nic".to_vec();
    let mut out_at = 0;
    flush_nic(&a, &mut out, &mut out_at).unwrap();
    assert!(out.is_empty());
    assert_eq!(out_at, 0);
    let mut got = [0u8; 9];
    b.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"hello-nic");
}
