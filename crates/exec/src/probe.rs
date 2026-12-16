//! Local TCP checks: the real `PortProbe`, and the connect probe that completes the readiness
//! check (S4 fallback).
use core::error::{AppError, ErrorKind};
use core::ports::PortProbe;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
#[must_use]
pub fn probe_connect(port: u16, timeout: Duration) -> bool {
    // The plugin may bind only one address family for "localhost".
    let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let v6 = SocketAddr::from((Ipv6Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&v4, timeout).is_ok()
        || TcpStream::connect_timeout(&v6, timeout).is_ok()
}
fn no_port(e: &std::io::Error) -> AppError {
    AppError::new(
        ErrorKind::PortBusy,
        "No free local port",
        &e.to_string(),
        true,
    )
}
/// `PortProbe` over real sockets on 127.0.0.1.
#[derive(Debug, Clone, Copy, Default)]
pub struct TcpPortProbe;
impl PortProbe for TcpPortProbe {
    fn is_free(&self, port: u16) -> bool {
        port != 0
            && TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
            && !probe_connect(port, CONNECT_TIMEOUT)
    }
    fn connect(&self, port: u16) -> bool {
        probe_connect(port, CONNECT_TIMEOUT)
    }
    fn pick_free(&self) -> Result<u16, AppError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| no_port(&e))?;
        listener
            .local_addr()
            .map(|a| a.port())
            .map_err(|e| no_port(&e))
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    #[test]
    fn busy_port_is_not_free_and_connectable() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let p = TcpPortProbe;
        assert!(!p.is_free(port));
        assert!(p.connect(port));
        drop(l);
        assert!(p.is_free(port));
        assert!(!p.connect(port));
        assert!(!p.is_free(0));
    }
    #[test]
    fn picked_port_is_free() {
        let p = TcpPortProbe;
        let port = p.pick_free().unwrap();
        assert!(p.is_free(port));
    }
}
