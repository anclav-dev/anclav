use std::io::Read;

use super::*;

const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn relay_to_host_proxy_preserves_half_closed_client_response() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("vault-proxy.sock");
    let path_file = dir.path().join(API_PROXY_PATH_FILE);
    fs::write(&path_file, sock_path.to_string_lossy().as_bytes()).unwrap();

    let request = b"GET /v1/models HTTP/1.0\r\nHost: localhost\r\n\r\n";
    let response = b"HTTP/1.0 200 OK\r\nContent-Length: 22\r\n\r\ncomplete-proxy-payload";

    let upstream = UnixListener::bind(&sock_path).unwrap();
    let upstream_thread = thread::spawn(move || {
        let (mut s, _) = upstream.accept().unwrap();
        s.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
        s.set_write_timeout(Some(IO_TIMEOUT)).unwrap();
        // Wait for the client's write-EOF before answering.
        let mut received = Vec::new();
        s.read_to_end(&mut received).unwrap();
        assert_eq!(received, request);
        s.write_all(response).unwrap();
    });

    let front = TcpListener::bind("127.0.0.1:0").unwrap();
    let front_addr = front.local_addr().unwrap();
    let pf = path_file.clone();
    let relay_thread = thread::spawn(move || {
        let (server_tcp, _) = front.accept().unwrap();
        relay_to_host_proxy(server_tcp, &pf)
    });

    let mut client = TcpStream::connect(front_addr).unwrap();
    client.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
    client.set_write_timeout(Some(IO_TIMEOUT)).unwrap();
    client.write_all(request).unwrap();
    client.shutdown(Shutdown::Write).unwrap();

    let mut got = Vec::new();
    client.read_to_end(&mut got).unwrap();
    assert_eq!(got, response);

    upstream_thread.join().unwrap();
    relay_thread.join().unwrap().unwrap();
}

#[test]
fn relay_to_sshd_preserves_half_closed_client_response() {
    let request = b"SSH-2.0-client-half-close\r\n";
    let response = b"SSH-2.0-server-complete-reply\r\n";

    let sshd = TcpListener::bind("127.0.0.1:0").unwrap();
    let sshd_port = sshd.local_addr().unwrap().port();
    let sshd_thread = thread::spawn(move || {
        let (mut s, _) = sshd.accept().unwrap();
        s.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
        s.set_write_timeout(Some(IO_TIMEOUT)).unwrap();
        // Wait for the client's write-EOF before answering.
        let mut received = Vec::new();
        s.read_to_end(&mut received).unwrap();
        assert_eq!(received, request);
        s.write_all(response).unwrap();
    });

    let (mut client, relay_side) = UnixStream::pair().unwrap();
    client.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
    client.set_write_timeout(Some(IO_TIMEOUT)).unwrap();
    let relay_thread = thread::spawn(move || relay_to_sshd(relay_side, sshd_port));

    client.write_all(request).unwrap();
    client.shutdown(Shutdown::Write).unwrap();

    let mut got = Vec::new();
    client.read_to_end(&mut got).unwrap();
    assert_eq!(got, response);

    sshd_thread.join().unwrap();
    relay_thread.join().unwrap().unwrap();
}
