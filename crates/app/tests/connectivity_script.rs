//! Runs the real fixed script of the connectivity preset with a POSIX shell and stub tools
//! (spec connectivity-preset 2.8, 3.1 to 3.6). The stubs record their argument vector and answer
//! from files, so no network is touched. The message texts in the fixtures are recorded from
//! implementation, not from a live node (criterion 3.7). Without a usable `sh` and `base64` the
//! tests print "skipped: needs bash" and pass, and the Linux CI job runs them for real.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stderr,
    dead_code
)]
mod common;
use spice_core::domain::connectivity::{
    build_command_from_encoded, encode_payload, script, ConnectivityRows,
};
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_sh() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("SPICECONEX_TEST_SH") {
        candidates.push(PathBuf::from(p));
    }
    // Resolve `sh` to an absolute path: the tests run it with a PATH that holds only the stubs.
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in ["sh", "sh.exe"] {
                let p = dir.join(name);
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }
    candidates.push(PathBuf::from(r"C:\Program Files\Git\usr\bin\sh.exe"));
    candidates.into_iter().find(|c| {
        Command::new(c)
            .args(["-c", "exit 0"])
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

/// Absolute path of a real `base64`, found through `sh` itself.
fn real_base64(sh: &Path) -> Option<String> {
    let out = Command::new(sh)
        .args(["-c", "command -v base64"])
        .output()
        .ok()?;
    let p = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if out.status.success() && !p.is_empty() {
        return Some(p);
    }
    // A Git for Windows `sh` started from a Windows PATH does not see its own tools.
    let sibling = sh.parent()?.join("base64.exe");
    sibling
        .exists()
        .then(|| sibling.to_string_lossy().replace('\\', "/"))
}

struct Lab {
    sh: PathBuf,
    root: PathBuf,
    base64: String,
}

fn lab(name: &str) -> Option<Lab> {
    // The script targets Linux nodes. An MSYS `sh` on Windows does not keep PATH to the stubs
    // (it adds its own /usr/bin), so the "no tool" cases are not hermetic there. Linux and macOS
    // CI run these tests for real.
    if cfg!(windows) {
        eprintln!("skipped: needs a POSIX host ({name})");
        return None;
    }
    let Some(sh) = find_sh() else {
        eprintln!("skipped: needs bash ({name})");
        return None;
    };
    let Some(base64) = real_base64(&sh) else {
        eprintln!("skipped: needs bash and base64 ({name})");
        return None;
    };
    let root = common::temp_dir(&format!("script-{name}"));
    for d in ["bin", "state", "ro"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    Some(Lab { sh, root, base64 })
}

impl Lab {
    fn slash(p: &Path) -> String {
        p.to_string_lossy().replace('\\', "/")
    }
    fn put_exec(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::write(&p, text.replace("\r\n", "\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    /// A stub tool: records its argv, then answers from `state/<tool>.<n>` (status line, then
    /// message line) or `state/<tool>.default`. No answer file means exit 0 and no output.
    fn stub(&self, tool: &str) {
        let text = format!(
            r#"#!/bin/sh
S="$STUB_STATE"
c=0
[ -f "$S/{tool}.count" ] && read c < "$S/{tool}.count"
c=$((c + 1))
printf '%s\n' "$c" > "$S/{tool}.count"
{{ printf 'ARGV {tool}'; for a in "$@"; do printf ' [%s]' "$a"; done; printf '\n'; }} >> "$S/log"
f="$S/{tool}.$c"
[ -f "$f" ] || f="$S/{tool}.default"
st=0
msg=
if [ -f "$f" ]; then
  {{ read st; read msg; }} < "$f"
fi
[ -n "$msg" ] && printf '%s\n' "$msg" >&2
exit "$st"
"#
        );
        self.put_exec(&format!("bin/{tool}"), &text);
    }
    fn base64_wrapper(&self) {
        self.put_exec(
            "bin/base64",
            &format!("#!/bin/sh\nexec '{}' \"$@\"\n", self.base64),
        );
    }
    fn answer(&self, tool: &str, n: usize, status: i32, msg: &str) {
        let name = if n == 0 {
            format!("{tool}.default")
        } else {
            format!("{tool}.{n}")
        };
        std::fs::write(
            self.root.join("state").join(name),
            format!("{status}\n{msg}\n"),
        )
        .unwrap();
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.root.join("state/log")).unwrap_or_default()
    }
    /// Run the command text. PATH holds only the stub directory. Returns (stdout, status).
    fn run(&self, command_text: &str) -> (String, i32) {
        let file = self.root.join("run.sh");
        std::fs::write(&file, command_text.replace("\r\n", "\n")).unwrap();
        let out = Command::new(&self.sh)
            .arg(Self::slash(&file))
            .current_dir(self.root.join("ro"))
            .env_clear()
            .env("PATH", self.root.join("bin"))
            .env("STUB_STATE", Self::slash(&self.root.join("state")))
            .output()
            .unwrap();
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            out.status.code().unwrap_or(-1),
        )
    }
    fn rows_text(&self, rows: &[(&str, u16)]) -> String {
        let owned: Vec<(String, u16)> = rows.iter().map(|(h, p)| ((*h).to_owned(), *p)).collect();
        ConnectivityRows::new(&owned)
            .unwrap()
            .command_text()
            .unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn grammar_ok(line: &str) -> bool {
    let p: Vec<&str> = line.split('|').collect();
    if p.first() != Some(&"SCX1") {
        return false;
    }
    if p.get(1) == Some(&"TOOL") {
        return p.len() == 3 && ["nc", "ncat", "devtcp", "none"].contains(&p[2]);
    }
    let idx = p
        .get(1)
        .is_some_and(|i| !i.is_empty() && i.bytes().all(|c| c.is_ascii_digit()));
    let kind = p
        .get(2)
        .is_some_and(|k| ["OK", "TIMEOUT", "REFUSED", "UNREACHABLE", "UNKNOWN"].contains(k));
    let detail = p.get(3).is_none_or(|d| {
        (1..=16).contains(&d.len())
            && d.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    });
    idx && kind && detail && p.len() <= 4
}

const CASES: [(&str, i32, &str, &str); 6] = [
    ("success", 0, "", "OK"),
    (
        "refused",
        1,
        "nc: connect to h port 80 (tcp) failed: Connection refused",
        "REFUSED",
    ),
    (
        "timeout",
        1,
        "nc: connect to h port 80 (tcp) failed: Connection timed out",
        "TIMEOUT",
    ),
    (
        "noroute",
        1,
        "nc: connect to h port 80 (tcp) failed: No route to host",
        "UNREACHABLE",
    ),
    (
        "dns",
        1,
        "nc: getaddrinfo for host \"h\" port 80: Name or service not known",
        "UNREACHABLE|dns",
    ),
    (
        "unlisted",
        3,
        "something the script has never seen",
        "UNKNOWN|x3",
    ),
];

fn bash_stub_is_usable(l: &Lab) {
    l.stub("bash");
    l.answer("bash", 0, 1, "bash: connect: Connection refused");
}

/// 3.1: every line of a 5-row run matches the grammar and no host is ever printed.
#[test]
fn stub_run_output_matches_protocol_grammar() {
    let Some(l) = lab("grammar") else { return };
    l.base64_wrapper();
    l.stub("nc");
    for (i, c) in [CASES[0], CASES[1], CASES[2], CASES[3], CASES[5]]
        .iter()
        .enumerate()
    {
        l.answer("nc", i + 1, c.1, c.2);
    }
    let rows = [
        ("db.internal.example", 5432),
        ("10.0.0.5", 443),
        ("2001:db8::1", 80),
        ("host_1", 22),
        ("zz.example", 65535),
    ];
    let (out, status) = l.run(&l.rows_text(&rows));
    assert_eq!(status, 0);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 6, "{out}");
    assert!(lines.iter().all(|x| grammar_ok(x)), "{out}");
    assert_eq!(lines[0], "SCX1|TOOL|nc");
    assert_eq!(
        &lines[1..],
        [
            "SCX1|0|OK",
            "SCX1|1|REFUSED",
            "SCX1|2|TIMEOUT",
            "SCX1|3|UNREACHABLE",
            "SCX1|4|UNKNOWN|x3"
        ]
    );
    for (h, _) in rows {
        assert!(!out.contains(h), "host printed: {h}");
    }
}

/// 3.2: no tool, or no base64, gives `none`, zero connections and exit 0.
#[test]
fn stub_run_without_tools_prints_none_and_connects_zero_times() {
    let Some(l) = lab("none") else { return };
    // Only base64: no nc, ncat or bash.
    l.base64_wrapper();
    let (out, status) = l.run(&l.rows_text(&[("a.example", 80)]));
    assert_eq!((out.as_str(), status), ("SCX1|TOOL|none\n", 0));
    assert_eq!(l.log(), "");
    // Tools but no base64.
    std::fs::remove_file(l.root.join("bin/base64")).unwrap();
    l.stub("nc");
    let (out, status) = l.run(&l.rows_text(&[("a.example", 80)]));
    assert_eq!((out.as_str(), status), ("SCX1|TOOL|none\n", 0));
    assert!(!l.log().contains("ARGV nc"), "{}", l.log());
}

/// 3.3: the limit is 5 seconds, and a connect that the limit cuts off is a TIMEOUT.
#[test]
fn stub_run_uses_5s_limit_and_sleep_gives_timeout() {
    let Some(l) = lab("timeout") else { return };
    l.base64_wrapper();
    bash_stub_is_usable(&l);
    l.stub("timeout");
    l.answer("timeout", 0, 124, "");
    let (out, status) = l.run(&l.rows_text(&[("slow.example", 8080)]));
    assert_eq!(status, 0);
    assert_eq!(out, "SCX1|TOOL|devtcp\nSCX1|0|TIMEOUT\n");
    let log = l.log();
    assert!(
        log.contains(
            "ARGV timeout [5] [bash] [-c] [exec 3<>\"/dev/tcp/$1/$2\"] [_] [slow.example] [8080]"
        ),
        "{log}"
    );
    // The probe resolves a service name that does not exist: it cannot connect anywhere.
    assert!(
        log.contains(
            "ARGV bash [-c] [exec 3<>\"/dev/tcp/$1/$2\"] [_] [127.0.0.1] [no_such_service]"
        ),
        "{log}"
    );
}

/// 3.4 and 3.5: three tools times six recorded messages. The script always exits 0.
#[test]
fn classification_fixtures_nc_ncat_devtcp_15_cases() {
    let mut count = 0;
    for tool in ["nc", "ncat", "devtcp"] {
        for (name, status, msg, want) in CASES {
            let Some(l) = lab(&format!("class-{tool}-{name}")) else {
                return;
            };
            l.base64_wrapper();
            let msg = msg.replace("nc:", &format!("{tool}:"));
            match tool {
                "nc" | "ncat" => {
                    l.stub(tool);
                    l.answer(tool, 0, status, &msg);
                }
                _ => {
                    bash_stub_is_usable(&l);
                    l.stub("timeout");
                    l.answer("timeout", 0, status, &msg);
                }
            }
            let (out, code) = l.run(&l.rows_text(&[("h.example", 80)]));
            assert_eq!(code, 0, "{tool} {name}");
            let first = format!("SCX1|TOOL|{tool}\n");
            assert!(out.starts_with(&first), "{tool} {name}: {out}");
            assert_eq!(
                out[first.len()..],
                format!("SCX1|0|{want}\n"),
                "{tool} {name}"
            );
            count += 1;
        }
    }
    assert_eq!(count, 18);
}

/// 3.6: the working directory is not written to, and all lines are printed.
#[test]
fn stub_run_in_read_only_dir_still_prints_all_lines() {
    let Some(l) = lab("readonly") else { return };
    l.base64_wrapper();
    l.stub("ncat");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(l.root.join("ro"), std::fs::Permissions::from_mode(0o555))
            .unwrap();
    }
    let (out, status) =
        l.run(&l.rows_text(&[("a.example", 1), ("b.example", 2), ("c.example", 3)]));
    assert_eq!(status, 0);
    assert_eq!(out.lines().count(), 4, "{out}");
    assert_eq!(
        std::fs::read_dir(l.root.join("ro")).unwrap().count(),
        0,
        "the script wrote a file"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(l.root.join("ro"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }
}

/// 2.8: hostile rows forced through the raw encoder. No sentinel file, every argument that
/// reaches a tool equals the row's host or port, and a bad row starts no tool.
#[test]
fn stub_run_hostile_rows_create_no_file_and_pass_argv_unchanged() {
    let Some(l) = lab("hostile") else { return };
    l.base64_wrapper();
    l.stub("nc");
    let sentinel = Lab::slash(&l.root.join("PWNED"));
    let hostile: Vec<String> = vec![
        format!("x;touch {sentinel}"),
        format!("$(touch {sentinel})"),
        format!("`touch {sentinel}`"),
        format!("x'; touch {sentinel}; '"),
        format!("x\" ; touch {sentinel} ; \""),
        format!("x|touch {sentinel}"),
        format!("x&&touch {sentinel}"),
        format!("x\ntouch {sentinel}"),
        "-e".to_owned(),
        "--help".to_owned(),
        "${IFS}".to_owned(),
        "é.example".to_owned(),
        "a b".to_owned(),
        "*".to_owned(),
        "-z".to_owned(),
        ".hidden".to_owned(),
    ];
    let mut pairs: Vec<(&str, u16)> = hostile.iter().map(|h| (h.as_str(), 80u16)).collect();
    pairs.push(("good.example", 8443));
    let encoded = encode_payload(pairs.iter().copied());
    let text = build_command_from_encoded(&encoded).unwrap();
    assert_eq!(text.split_once('\n').unwrap().1, script());
    let (out, status) = l.run(&text);
    assert_eq!(status, 0, "{out}");
    assert!(!l.root.join("PWNED").exists(), "an injected command ran");
    assert!(grammar_lines(&out), "{out}");
    let log = l.log();
    // Only the good row reached the tool, with fixed flags and its own values.
    let calls: Vec<&str> = log.lines().filter(|x| x.starts_with("ARGV nc")).collect();
    assert_eq!(
        calls,
        ["ARGV nc [-v] [-z] [-w] [5] [--] [good.example] [8443]"],
        "{log}"
    );
    let bad_rows = out
        .lines()
        .filter(|x| x.ends_with("|UNKNOWN|bad_row"))
        .count();
    assert!(bad_rows >= hostile.len(), "{out}");
}

fn grammar_lines(out: &str) -> bool {
    out.lines().all(grammar_ok)
}

/// The same hostile data cannot reach a tool through the other two tool paths either.
#[test]
fn hostile_rows_start_no_ncat_or_devtcp_tool() {
    for tool in ["ncat", "devtcp"] {
        let Some(l) = lab(&format!("hostile-{tool}")) else {
            return;
        };
        l.base64_wrapper();
        if tool == "ncat" {
            l.stub("ncat");
        } else {
            bash_stub_is_usable(&l);
            l.stub("timeout");
        }
        let encoded = encode_payload([("x;id", 80u16), ("$(id)", 80), ("ok.example", 81)]);
        let (out, status) = l.run(&build_command_from_encoded(&encoded).unwrap());
        assert_eq!(status, 0);
        assert!(grammar_lines(&out), "{out}");
        let calls = l
            .log()
            .lines()
            .filter(|x| x.contains("[ok.example]"))
            .count();
        assert_eq!(calls, 1, "{}", l.log());
        assert!(
            !l.log().contains("x;id") && !l.log().contains("$(id)"),
            "{}",
            l.log()
        );
    }
}

/// The script is POSIX sh. AWS-RunShellScript may run it under dash, so run it there too when a
/// dash is installed (Debian and Ubuntu runners have one). Otherwise this prints a skip line.
#[test]
fn script_runs_under_dash_when_available() {
    let dash = ["/bin/dash", "/usr/bin/dash"]
        .into_iter()
        .map(PathBuf::from)
        .find(|c| {
            Command::new(c)
                .args(["-c", "exit 0"])
                .output()
                .is_ok_and(|o| o.status.success())
        });
    let Some(dash) = dash else {
        eprintln!("skipped: needs dash");
        return;
    };
    let Some(mut l) = lab("dash") else { return };
    l.sh = dash;
    l.base64_wrapper();
    l.stub("nc");
    l.answer("nc", 1, 0, "");
    l.answer(
        "nc",
        2,
        1,
        "nc: connect to h port 80 (tcp) failed: Connection refused",
    );
    let (out, status) = l.run(&l.rows_text(&[("a.example", 80), ("b.example", 81)]));
    assert_eq!(status, 0);
    assert_eq!(out, "SCX1|TOOL|nc\nSCX1|0|OK\nSCX1|1|REFUSED\n");
}
