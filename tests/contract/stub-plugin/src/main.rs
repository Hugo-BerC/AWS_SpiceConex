//! Stub of the Session Manager plugin and of `credential_process` for spikes S1, S3 and S4.
//! Modes: `plugin`, `portforward <port> [--document NAME] [--silent]`, `cred`.
#![forbid(unsafe_code)]
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const RESPONSE_VAR: &str = "AWS_SSM_START_SESSION_RESPONSE";

fn out(line: &str) {
    let mut h = io::stdout().lock();
    let _ = writeln!(h, "{line}");
    let _ = h.flush();
}

fn err(line: &str) {
    let mut h = io::stderr().lock();
    let _ = writeln!(h, "{line}");
    let _ = h.flush();
}

fn spawn_stdin_watcher(report_bytes: bool) {
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        let mut buf = [0u8; 64];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => {
                    if report_bytes {
                        out("STDIN_EOF");
                    }
                    std::process::exit(0);
                }
                Ok(n) => {
                    for b in &buf[..n] {
                        if report_bytes {
                            out(&format!("BYTE 0x{b:02x}"));
                            if *b == b'q' {
                                std::process::exit(0);
                            }
                        }
                    }
                }
            }
        }
    });
}

fn plugin_mode() -> ExitCode {
    let token = std::env::var(RESPONSE_VAR).ok();
    let in_argv = token
        .as_deref()
        .map(|t| std::env::args().any(|a| a.contains(t)))
        .unwrap_or(false);
    out(&format!(
        "STUB env_present={} token_in_argv={in_argv}",
        token.is_some()
    ));
    if let Some(t) = &token {
        out(&format!("STUB token_len={}", t.len()));
    }
    spawn_stdin_watcher(true);
    let mut last = None;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        let now = terminal_size::terminal_size().map(|(w, h)| (h.0, w.0));
        if now != last {
            match now {
                Some((rows, cols)) => out(&format!("SIZE rows={rows} cols={cols}")),
                None => out("SIZE unknown"),
            }
            last = now;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    ExitCode::SUCCESS
}

fn portforward_mode(args: &[String]) -> ExitCode {
    let Some(port) = args.first().and_then(|p| p.parse::<u16>().ok()) else {
        err("ERROR: missing or invalid port");
        return ExitCode::from(2);
    };
    let silent = args.iter().any(|a| a == "--silent");
    let document = args
        .iter()
        .position(|a| a == "--document")
        .and_then(|i| args.get(i + 1))
        .map_or("unspecified", String::as_str);
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            err(&format!("ERROR: cannot bind local port {port}: {e}"));
            return ExitCode::from(1);
        }
    };
    out(&format!(
        "Starting session with SessionId: stub-session document={document}"
    ));
    out(&format!("Port {port} opened for sessionId stub-session."));
    if !silent {
        out("Waiting for connections...");
    }
    spawn_stdin_watcher(false);
    if listener.set_nonblocking(true).is_err() {
        return ExitCode::from(1);
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        let _ = listener.accept();
        std::thread::sleep(Duration::from_millis(20));
    }
    ExitCode::SUCCESS
}

fn cred_mode() -> ExitCode {
    out(
        r#"{"Version":1,"AccessKeyId":"ASIASTUBSTUBSTUB0000","SecretAccessKey":"stub-secret","SessionToken":"stub-token","Expiration":"2099-01-01T00:00:00Z"}"#,
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("plugin") => plugin_mode(),
        Some("portforward") => portforward_mode(&args[1..]),
        Some("cred") => cred_mode(),
        _ => {
            err("usage: stub-plugin plugin | portforward <port> | cred");
            ExitCode::from(2)
        }
    }
}
