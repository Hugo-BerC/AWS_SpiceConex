//! Stub of the Session Manager plugin and of `credential_process` for spikes S1, S3 and S4.
//! Modes: `plugin`, `portforward <port> [--document NAME] [--silent]`, `cred`,
//! `aws-export <file> | --exit <code> <stderr> | --sleep | --env-probe <VAR>` and `aws-login --exit <code> | --sleep`.
//! When argv[1] is `AWS_SSM_START_SESSION_RESPONSE` it acts as the real plugin: argv is
//! `[VAR, region, "StartSession", profile, request_json, endpoint]` and the response JSON is in the
//! environment. Knobs, passed through the environment: `STUB_MODE=silent|exit_early|flood`,
//! `STUB_STDERR_CANARY=<text>`, `STUB_STDOUT_CANARY=<text>` (both printed by `exit_early`), `STUB_FLOOD_BYTES=<n>`.
//! The last two stand in for `aws configure export-credentials` and `aws sso login`; any further arguments are ignored.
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

/// Text between `"key":"` and the next quote in a flat JSON string (stub-only, no escapes).
fn json_str<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let marker = format!("\"{key}\":\"");
    let start = json.find(&marker)? + marker.len();
    let len = json[start..].find('"')?;
    Some(&json[start..start + len])
}
/// `localPortNumber` from the request JSON: `"localPortNumber":["15432"]`.
fn json_local_port(json: &str) -> Option<u16> {
    let marker = "\"localPortNumber\":[\"";
    let start = json.find(marker)? + marker.len();
    let len = json[start..].find('"')?;
    json[start..start + len].parse().ok()
}
fn token_in_argv(token: Option<&str>) -> bool {
    let Some(t) = token else {
        return false;
    };
    let value = json_str(t, "TokenValue").filter(|v| !v.is_empty());
    std::env::args().any(|a| a.contains(t) || value.is_some_and(|v| a.contains(v)))
}
/// STUB_ENV_PROBE=A,B makes the stub print which of those variables it inherited (contract test).
fn report_env_probe() {
    if let Ok(names) = std::env::var("STUB_ENV_PROBE") {
        let present: Vec<&str> = names
            .split(',')
            .filter(|n| !n.is_empty() && std::env::var_os(n).is_some())
            .collect();
        out(&format!("STUB env_probe present=[{}]", present.join(",")));
    }
}
fn real_plugin_mode(args: &[String]) -> ExitCode {
    let request_json = args.get(4).map_or("", String::as_str);
    let knob = std::env::var("STUB_MODE").unwrap_or_default();
    report_env_probe();
    if knob == "exit_early" {
        err(&std::env::var("STUB_STDERR_CANARY").unwrap_or_else(|_| "stub: exiting early".into()));
        return ExitCode::from(3);
    }
    if knob == "flood" {
        let total: usize = std::env::var("STUB_FLOOD_BYTES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1024 * 1024);
        let chunk = vec![b'x'; 1000];
        let mut sent = 0;
        let mut h = io::stdout().lock();
        while sent < total {
            let n = chunk.len().min(total - sent);
            if h.write_all(&chunk[..n]).is_err() {
                return ExitCode::from(1);
            }
            sent += n;
        }
        let _ = writeln!(h, "\nFLOOD_DONE");
        let _ = h.flush();
        return ExitCode::SUCCESS;
    }
    let is_port_forward =
        json_str(request_json, "DocumentName").is_some_and(|d| d.contains("PortForwarding"));
    if !is_port_forward {
        return plugin_mode();
    }
    let Some(port) = json_local_port(request_json) else {
        err("ERROR: request has no localPortNumber");
        return ExitCode::from(2);
    };
    let token = std::env::var(RESPONSE_VAR).ok();
    out(&format!(
        "STUB env_present={} token_in_argv={}",
        token.is_some(),
        token_in_argv(token.as_deref())
    ));
    let mut forward = vec!["portforward".to_owned(), port.to_string()];
    if knob == "silent" {
        forward.push("--silent".to_owned());
    }
    portforward_mode(&forward[1..])
}
fn plugin_mode() -> ExitCode {
    let token = std::env::var(RESPONSE_VAR).ok();
    let in_argv = token_in_argv(token.as_deref());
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

/// `configure list-profiles` and `configure get <key> --profile <p>`, answered from the file in
/// `AWS_CONFIG_FILE` as the real CLI would (section names after `profile `, and `[default]`).
fn cli_config_mode(args: &[String]) -> Option<ExitCode> {
    let list = args.iter().any(|a| a == "list-profiles");
    let get = args.iter().position(|a| a == "get");
    if !list && get.is_none() {
        return None;
    }
    let text = std::env::var_os("AWS_CONFIG_FILE")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(h) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name = if h == "default" {
                Some("default".to_owned())
            } else {
                h.strip_prefix("profile ").map(|n| n.trim().to_owned())
            };
            if let Some(n) = name {
                sections.push((n, Vec::new()));
            } else {
                sections.push((String::new(), Vec::new()));
            }
        } else if let (Some((k, _)), Some(last)) = (line.split_once('='), sections.last_mut()) {
            let v = line.split_once('=').map_or("", |(_, v)| v.trim());
            last.1.push((k.trim().to_owned(), v.to_owned()));
        }
    }
    if list {
        for (n, _) in sections.iter().filter(|(n, _)| !n.is_empty()) {
            out(n);
        }
        return Some(ExitCode::SUCCESS);
    }
    let key = get.and_then(|i| args.get(i + 1));
    let profile = args
        .iter()
        .position(|a| a == "--profile")
        .and_then(|i| args.get(i + 1));
    let found = sections
        .iter()
        .filter(|(n, _)| Some(n) == profile)
        .find_map(|(_, keys)| keys.iter().find(|(k, _)| Some(k) == key));
    Some(if let Some((_, v)) = found {
        out(v);
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
fn aws_export_mode(args: &[String]) -> ExitCode {
    if let Some(code) = cli_config_mode(args) {
        return code;
    }
    match args.first().map(String::as_str) {
        Some("--exit") => {
            let code = args.get(1).and_then(|c| c.parse::<u8>().ok()).unwrap_or(1);
            err(args.get(2).map_or("", String::as_str));
            ExitCode::from(code)
        }
        Some("--sleep") => {
            std::thread::sleep(Duration::from_secs(30));
            ExitCode::SUCCESS
        }
        Some("--env-probe") => {
            let var = args.get(1).map_or("", String::as_str);
            let state = if std::env::var_os(var).is_some() {
                "present"
            } else {
                "absent"
            };
            err(&format!("ENV {var} {state}"));
            ExitCode::from(1)
        }
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => {
                out(&text);
                ExitCode::SUCCESS
            }
            Err(e) => {
                err(&format!("ERROR: cannot read {path}: {e}"));
                ExitCode::from(2)
            }
        },
        None => ExitCode::from(2),
    }
}

fn aws_login_mode(args: &[String]) -> ExitCode {
    if let Some(code) = cli_config_mode(args) {
        return code;
    }
    match args.first().map(String::as_str) {
        Some("--sleep") => {
            std::thread::sleep(Duration::from_secs(30));
            ExitCode::SUCCESS
        }
        Some("--exit") => {
            ExitCode::from(args.get(1).and_then(|c| c.parse::<u8>().ok()).unwrap_or(1))
        }
        _ => ExitCode::from(2),
    }
}

/// When STUB_ARGV_LOG names a file, append this process's argument vector (canary tests read it).
fn log_argv(args: &[String]) {
    if let Some(path) = std::env::var_os("STUB_ARGV_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{}", args.join(" "));
        }
    }
}

/// --version: prints STUB_VERSION (default 1.2.764.0) and exits with STUB_VERSION_EXIT
/// (default 0). STUB_VERSION_SLEEP=1 hangs instead, for the timeout test.
fn version_mode() -> ExitCode {
    if std::env::var_os("STUB_VERSION_SLEEP").is_some() {
        std::thread::sleep(Duration::from_secs(120));
    }
    out(&std::env::var("STUB_VERSION").unwrap_or_else(|_| "1.2.764.0".to_owned()));
    let code = std::env::var("STUB_VERSION_EXIT")
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0);
    ExitCode::from(code)
}

fn aws_list_mode(args: &[String]) -> ExitCode {
    let Some(Ok(text)) = args.first().map(std::fs::read_to_string) else {
        return ExitCode::from(2);
    };
    let rest = &args[1..];
    if rest.iter().any(|a| a == "list-profiles") {
        // STUB_LIST_FAIL=<stderr>: the listing fails with exit 255 and that stderr.
        if let Ok(text) = std::env::var("STUB_LIST_FAIL") {
            err(&text);
            return ExitCode::from(255);
        }
        for line in text.lines().filter(|l| !l.contains('|')) {
            out(line);
        }
        return ExitCode::SUCCESS;
    }
    let after = |flag: &str| {
        rest.iter()
            .position(|a| a == flag)
            .and_then(|i| rest.get(i + 1))
    };
    // `configure set <key> <value> --profile <p>`: adds the `<p>|<key>` line, so a later `get`
    // finds it. STUB_SET_FAIL makes it fail with exit 255.
    if let Some(i) = rest.iter().position(|a| a == "set") {
        if std::env::var_os("STUB_SET_FAIL").is_some() {
            err("could not write config");
            return ExitCode::from(255);
        }
        let (Some(k), Some(p), Some(path)) = (rest.get(i + 1), after("--profile"), args.first())
        else {
            return ExitCode::from(2);
        };
        let line = format!("{p}|{k}\n");
        let written = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .and_then(|mut f| f.write_all(line.as_bytes()));
        return if written.is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(2)
        };
    }
    let key = rest
        .iter()
        .position(|a| a == "get")
        .and_then(|i| rest.get(i + 1));
    match (after("--profile"), key) {
        (Some(p), Some(k)) if text.lines().any(|l| l == format!("{p}|{k}")) => {
            out("x");
            ExitCode::SUCCESS
        }
        _ => ExitCode::from(1),
    }
}
/// A stateful fake `aws` for the sign-in flow tests (env knobs, all optional):
/// `STUB_STATE_DIR` (where the fake token marker lives), `STUB_PROFILES_N` (default 3),
/// `STUB_LOGIN_DELAY_MS`, `STUB_BROWSER_HOLD=1` (a grandchild keeps stdout and stderr open after
/// the login exits, like a browser opener), `STUB_LOGIN_EXIT`, `STUB_ENV_LOG` (names of inherited
/// variables are appended there). `sso login` reads stdin to EOF first, so an inherited terminal
/// would hang it. `export-credentials` fails with the expired-token text until a login succeeded.
fn aws_fake_mode(args: &[String]) -> ExitCode {
    if let Some(path) = std::env::var_os("STUB_ENV_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let names: Vec<String> = std::env::vars_os()
                .map(|(k, _)| k.to_string_lossy().into_owned())
                .collect();
            let _ = writeln!(f, "{}", names.join(","));
        }
    }
    let has = |w: &str| args.iter().any(|a| a == w);
    let state = std::env::var_os("STUB_STATE_DIR").map(std::path::PathBuf::from);
    let marker = state.as_ref().map(|d| d.join("token"));
    if has("--version") {
        out("aws-cli/2.99.0 Python/3.11.0 Stub/arm64 prompt/off");
        return ExitCode::SUCCESS;
    }
    if has("list-profiles") {
        if let Ok(text) = std::env::var("STUB_LIST_FAIL") {
            err(&text);
            return ExitCode::from(255);
        }
        let n: usize = std::env::var("STUB_PROFILES_N")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3);
        for i in (0..n).rev() {
            out(&format!("acct-{i:03}-AdministratorAccess"));
        }
        out("default");
        return ExitCode::SUCCESS;
    }
    if has("get") {
        return if has("region") {
            out("us-west-2");
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    if has("export-credentials") {
        return if marker.as_ref().is_some_and(|m| m.is_file()) {
            cred_mode()
        } else {
            err("Error loading SSO Token: Token for corp does not exist");
            ExitCode::from(253)
        };
    }
    if has("list") {
        out("      Name                    Value             Type    Location");
        out("      ----                    -----             ----    --------");
        out("   profile  acct-001-AdministratorAccess      manual    --profile");
        out("access_key     ****************ABCD              sso");
        out("secret_key     ****************ABCD              sso");
        out("    region                us-west-2      config-file    ~/.aws/config");
        return ExitCode::SUCCESS;
    }
    if has("sso") && has("login") {
        let mut sink = Vec::new();
        let _ = io::stdin().read_to_end(&mut sink);
        out("Attempting to automatically open the SSO authorization page in your default browser.");
        if std::env::var_os("STUB_BROWSER_HOLD").is_some() {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe)
                    .arg("hold")
                    .stdin(std::process::Stdio::null())
                    .spawn();
            }
        }
        let delay: u64 = std::env::var("STUB_LOGIN_DELAY_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        std::thread::sleep(Duration::from_millis(delay));
        let code: u8 = std::env::var("STUB_LOGIN_EXIT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if code != 0 {
            err("Error: browser approval failed");
            return ExitCode::from(code);
        }
        if let Some(m) = marker {
            let _ = std::fs::write(m, b"ok");
        }
        out("Successfully logged into Start URL: https://example.invalid/start");
        return ExitCode::SUCCESS;
    }
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    log_argv(&args);
    match args.first().map(String::as_str) {
        Some("plugin") => plugin_mode(),
        Some(RESPONSE_VAR) => real_plugin_mode(&args),
        Some("--version") => version_mode(),
        Some("portforward") => portforward_mode(&args[1..]),
        Some("cred") => cred_mode(),
        Some("aws-fake") => aws_fake_mode(&args[1..]),
        Some("hold") => {
            std::thread::sleep(Duration::from_secs(8));
            ExitCode::SUCCESS
        }
        Some("aws-export") => aws_export_mode(&args[1..]),
        Some("aws-login") => aws_login_mode(&args[1..]),
        // `aws-list <file> configure ...`: stands in for `aws configure list-profiles` (prints the
        // file's lines without `|`) and `aws configure get <key> --profile <p>` (success when the
        // file has a `<p>|<key>` line, exit 1 otherwise).
        Some("aws-list") => aws_list_mode(&args[1..]),
        _ => {
            err("usage: stub-plugin plugin | portforward <port> | cred");
            ExitCode::from(2)
        }
    }
}
