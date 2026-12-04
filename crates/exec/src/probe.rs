//! Local TCP readiness probe, the S4 fallback when the plugin line is absent.
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

#[must_use]
pub fn probe_connect(port: u16, timeout: Duration) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&addr, timeout).is_ok()
}
