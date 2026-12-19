use std::net::TcpListener;
use std::os::unix::net::UnixListener;

use super::*;

#[test]
fn ping_timeout_closes_silent_half_open_socket() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let u_listener = UnixListener::bind(&sock).unwrap();
    let tcp_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = TcpStream::connect(tcp_listener.local_addr().unwrap()).unwrap();
    let (server_tcp, _) = tcp_listener.accept().unwrap();
    let unix_client = UnixStream::connect(&sock).unwrap();
    let (_unix_srv, _) = u_listener.accept().unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let c = Arc::clone(&cancelled);
    let t = thread::spawn(move || {
        let _ = bridge_with_keepalive(
            server_tcp,
            unix_client,
            &c,
            None,
            Duration::from_millis(30),
            Duration::from_millis(90),
        );
    });
    client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut buf = Vec::new();
    assert_eq!(
        read_ws_frame(&mut client, &mut buf).unwrap().unwrap(),
        (0x9, &b"anclav"[..])
    );
    t.join().unwrap();
    assert!(cancelled.load(Ordering::Acquire));
}
