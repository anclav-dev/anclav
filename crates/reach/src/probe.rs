//! Synchronous adapter wrapper over `anclav_net::probe_proxy_protocol`
//! using a dedicated current-thread Tokio runtime (matching `ThroughExit::reach`).

use anclav_app::{AdapterError, BootEntry};

use crate::net_entry;

/// Probes whether `host:port` speaks SOCKS5 or HTTP CONNECT strictly through
/// `entry` (fail-closed, zero credentials sent).
pub fn probe_proxy_protocol(
    entry: &BootEntry,
    host: &str,
    port: u16,
    has_auth: bool,
) -> Result<anclav_net::ProxyProtocolProbe, AdapterError> {
    let entry = net_entry(entry)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    Ok(runtime.block_on(anclav_net::probe_proxy_protocol(&entry, host, port, has_auth)))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use anclav_app::BootEntry;
    use anclav_net::ProxyProtocolProbe;

    use super::probe_proxy_protocol;

    #[test]
    fn probe_wrapper_detects_socks5_over_direct_entry() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 3];
            sock.read_exact(&mut buf).unwrap();
            assert_eq!(buf, [0x05, 0x01, 0x00]);
            sock.write_all(&[0x05, 0x00]).unwrap();
        });

        let result = probe_proxy_protocol(&BootEntry::Direct, "127.0.0.1", port, false).unwrap();
        assert_eq!(result, ProxyProtocolProbe::Socks5);
        server.join().unwrap();
    }
}
