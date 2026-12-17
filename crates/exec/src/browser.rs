//! Open the local end of a tunnel in the user's default browser. The URL is built here from a
//! port number only (`http://localhost:<port>/`), so no host, scheme or path from anywhere else can
//! reach the opener. The opener is a fixed system program per OS, started with an argument vector
//! (never a shell) and a cleaned environment.
use std::process::{Command, Stdio};

/// The only address this module opens.
pub fn local_http_url(port: u16) -> Option<String> {
    (port != 0).then(|| format!("http://localhost:{port}/"))
}

/// Program and arguments that open `url` with the system's default handler.
fn opener(url: &str) -> (String, Vec<String>) {
    if cfg!(target_os = "macos") {
        ("/usr/bin/open".to_owned(), vec![url.to_owned()])
    } else if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned());
        (
            format!(r"{root}\System32\rundll32.exe"),
            vec!["url.dll,FileProtocolHandler".to_owned(), url.to_owned()],
        )
    } else {
        ("/usr/bin/xdg-open".to_owned(), vec![url.to_owned()])
    }
}

/// Variables a desktop opener needs to find the user's session and browser. Nothing else (no
/// `AWS_*`) is passed on.
const KEEP_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LANG",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XDG_RUNTIME_DIR",
    "XDG_CURRENT_DESKTOP",
    "XDG_DATA_DIRS",
    "XDG_CONFIG_DIRS",
    "DBUS_SESSION_BUS_ADDRESS",
    "SystemRoot",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
];

/// Open `http://localhost:<port>/` in the default browser. Returns the URL that was opened.
pub fn open_local_http(port: u16) -> Result<String, String> {
    let url = local_http_url(port).ok_or_else(|| "No local port".to_owned())?;
    let (program, args) = opener(&url);
    let mut cmd = Command::new(&program);
    cmd.args(&args)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for k in KEEP_ENV {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| format!("The browser opener {program} could not start"))?;
    // The opener exits after handing the URL to the browser; reap it off this thread.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_is_exactly_http_localhost_and_the_port() {
        assert_eq!(
            local_http_url(8080).as_deref(),
            Some("http://localhost:8080/")
        );
        assert_eq!(
            local_http_url(65535).as_deref(),
            Some("http://localhost:65535/")
        );
        assert_eq!(local_http_url(0), None);
    }

    #[test]
    fn the_opener_gets_the_url_as_one_argument_and_no_shell() {
        let (program, args) = opener("http://localhost:1/");
        assert_eq!(args.last().map(String::as_str), Some("http://localhost:1/"));
        for shell in ["cmd", "powershell", "sh", "bash"] {
            assert!(!program.to_lowercase().ends_with(shell), "{program}");
            assert!(!program.to_lowercase().ends_with(&format!("{shell}.exe")));
        }
    }
}
