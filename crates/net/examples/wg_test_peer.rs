//! Runs the WireGuard test peer on its own, for trying the exit by hand and for
//! measurements: writes the client's wg-quick configuration to the file named as
//! the first argument, then serves until stopped.
//!
//! `cargo run --example wg_test_peer --features test-peer -- /tmp/wg-test.conf`
#![allow(clippy::print_stdout, reason = "an example prints what it does")]

use anclav_net::test_peer::TestPeer;

fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "wg-test.conf".into());
    let peer = TestPeer::start();
    std::fs::write(&path, peer.conf())?;
    println!(
        "test peer on 127.0.0.1:{}; client configuration in {path}",
        peer.port
    );
    loop {
        std::thread::park();
    }
}
