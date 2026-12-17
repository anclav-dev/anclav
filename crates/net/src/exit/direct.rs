//! The system exit: the host resolves the name when the guest connects and connects
//! from its own network, over IPv4, never to itself, its networks or the network's
//! own public address (`resolve`, `guard`).

use std::time::Duration;

use tokio::net::TcpStream;

use super::{ExitError, Target, resolve};
use crate::Why;
use crate::guard::Screen;

/// Per address tried; a name with several addresses moves on to the next one.
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(10);

pub async fn connect(target: &Target, screen: &Screen) -> Result<TcpStream, ExitError> {
    let mut last = None;
    for addr in resolve::addresses(target, screen).await? {
        match tokio::time::timeout(ATTEMPT_TIMEOUT, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => {
                s.set_nodelay(true)?;
                return Ok(s);
            }
            Ok(Err(e)) => last = Some(e),
            Err(_) => last = Some(std::io::ErrorKind::TimedOut.into()),
        }
    }
    Err(last.map_or(ExitError::Refused(Why::NoAddress), ExitError::Connect))
}
