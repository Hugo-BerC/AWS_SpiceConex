//! Local check of a running tunnel: a TCP connect to the local port, and on request one short
//! HTTP HEAD. Only the user's own loopback address is touched. Output is display text.
use crate::dto::TunnelTestDto;
use spice_core::redact::redact;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);

fn connect(port: u16) -> Option<(TcpStream, &'static str)> {
    let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    if let Ok(s) = TcpStream::connect_timeout(&v4, CONNECT_TIMEOUT) {
        return Some((s, "127.0.0.1"));
    }
    let v6 = SocketAddr::from((Ipv6Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&v6, CONNECT_TIMEOUT)
        .ok()
        .map(|s| (s, "::1"))
}

/// First line of an HTTP reply, printable ASCII only, at most 80 characters.
fn status_line(raw: &[u8]) -> String {
    let line = raw.split(|b| *b == b'\n').next().unwrap_or_default();
    let text: String = line
        .iter()
        .filter(|b| (0x20..0x7f).contains(*b))
        .take(80)
        .map(|b| char::from(*b))
        .collect();
    redact(&text)
}

/// Connect to the local end of a tunnel. With `http` it also sends one `HEAD /`.
#[must_use]
pub fn test_local(port: u16, http: bool) -> TunnelTestDto {
    let start = Instant::now();
    let Some((mut stream, addr)) = connect(port) else {
        return TunnelTestDto {
            ok: false,
            millis: u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX),
            address: format!("localhost:{port}"),
            http_status: None,
            message: "Nothing accepts connections on the local port. If the plugin runs, the remote port of the node may be closed.".to_owned(),
        };
    };
    let millis = u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX);
    let address = if addr == "::1" {
        format!("[::1]:{port}")
    } else {
        format!("{addr}:{port}")
    };
    if !http {
        return TunnelTestDto {
            ok: true,
            millis,
            address,
            http_status: None,
            message: "TCP connect succeeded. This only proves the local end listens.".to_owned(),
        };
    }
    let _ = stream.set_read_timeout(Some(HTTP_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HTTP_TIMEOUT));
    let sent = stream.write_all(b"HEAD / HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    let mut buf = [0_u8; 256];
    let n = if sent.is_ok() {
        stream.read(&mut buf).unwrap_or(0)
    } else {
        0
    };
    if n == 0 {
        return TunnelTestDto {
            ok: true,
            millis,
            address,
            http_status: None,
            message: "Connected, but the service sent no HTTP reply (it may not speak HTTP, or the remote port is closed).".to_owned(),
        };
    }
    let line = status_line(&buf[..n]);
    TunnelTestDto {
        ok: true,
        millis,
        address,
        http_status: Some(line),
        message: "Connected and the service answered.".to_owned(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn open_port_connects_and_closed_port_does_not() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(test_local(port, false).ok);
        drop(l);
        assert!(!test_local(port, false).ok);
    }

    #[test]
    fn http_status_line_is_returned_printable_only() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut b = [0_u8; 64];
            let _ = s.read(&mut b);
            s.write_all(b"HTTP/1.1 200 OK\x07\r\nServer: x\r\n\r\n")
                .unwrap();
        });
        let r = test_local(port, true);
        t.join().unwrap();
        assert_eq!(r.http_status.as_deref(), Some("HTTP/1.1 200 OK"));
    }
}
