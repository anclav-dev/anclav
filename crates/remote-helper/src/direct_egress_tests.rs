use std::net::TcpListener;

use super::*;

/// A SOCKS5 request for `target` (`ATYP` name or address) after a no-auth greeting;
/// the reply code.
fn ask(client: &mut UnixStream, atyp: u8, target: &[u8], port: u16) -> u8 {
    client.write_all(&[VERSION, 1, NO_AUTH]).unwrap();
    let mut chosen = [0_u8; 2];
    client.read_exact(&mut chosen).unwrap();
    assert_eq!(chosen, [VERSION, NO_AUTH]);
    let mut req = vec![VERSION, CONNECT, 0, atyp];
    if atyp == ATYP_NAME {
        req.push(u8::try_from(target.len()).unwrap());
    }
    req.extend_from_slice(target);
    req.extend_from_slice(&port.to_be_bytes());
    client.write_all(&req).unwrap();
    let mut answer = [0_u8; 10];
    client.read_exact(&mut answer).unwrap();
    answer[1]
}

fn served(own: Vec<IpAddr>) -> UnixStream {
    let (client, server) = UnixStream::pair().unwrap();
    thread::spawn(move || serve(server, &own));
    client
}

#[test]
fn the_servers_loopback_and_metadata_are_refused_by_address_and_by_name() {
    let local = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = local.local_addr().unwrap().port();
    local.set_nonblocking(true).unwrap();
    for (atyp, target) in [
        (ATYP_V4, &[127, 0, 0, 1][..]),
        (ATYP_V4, &[169, 254, 169, 254][..]),
        (ATYP_V6, &Ipv6Addr::LOCALHOST.octets()[..]),
        (ATYP_NAME, b"localhost".as_slice()),
        (ATYP_NAME, b"127.0.0.1".as_slice()),
        (ATYP_NAME, b"169.254.169.254".as_slice()),
    ] {
        let mut client = served(Vec::new());
        assert_eq!(
            ask(&mut client, atyp, target, port),
            REPLY_NOT_ALLOWED,
            "{target:?}"
        );
    }
    assert_eq!(
        local.accept().unwrap_err().kind(),
        ErrorKind::WouldBlock,
        "nothing reached the server's own service"
    );
}

#[test]
fn the_servers_own_public_address_is_refused() {
    let mut client = served(vec!["93.184.215.14".parse().unwrap()]);
    assert_eq!(
        ask(&mut client, ATYP_V4, &[93, 184, 215, 14], 443),
        REPLY_NOT_ALLOWED
    );
}

#[test]
fn only_connect_is_served() {
    let (mut client, server) = UnixStream::pair().unwrap();
    thread::spawn(move || serve(server, &[]));
    client.write_all(&[VERSION, 1, NO_AUTH]).unwrap();
    let mut chosen = [0_u8; 2];
    client.read_exact(&mut chosen).unwrap();
    // UDP ASSOCIATE (3): refused.
    client
        .write_all(&[VERSION, 3, 0, ATYP_V4, 1, 1, 1, 1, 0, 53])
        .unwrap();
    let mut answer = [0_u8; 10];
    client.read_exact(&mut answer).unwrap();
    assert_eq!(answer[1], REPLY_COMMAND);
}
