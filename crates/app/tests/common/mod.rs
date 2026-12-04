//! Shared helpers for the app integration tests (stub `aws`, temp dirs, canary scan).
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Seeded fake secrets. They must never reach a log, the audit file, UI state, argv or error text.
pub const AKID: &str = "AKIACANARY0000000001";
pub const SECRET: &str = "canary-secret-access-key-0001";
pub const TOKEN: &str = "canary-session-token-0001";
pub const TOKEN_VALUE: &str = "canary-token-value-0001";

pub fn canaries() -> [&'static str; 4] {
    [AKID, SECRET, TOKEN, TOKEN_VALUE]
}

/// Canaries present in `haystack`.
pub fn find_canaries(haystack: &str) -> Vec<&'static str> {
    canaries()
        .into_iter()
        .filter(|c| haystack.contains(c))
        .collect()
}

/// Text carrying every canary in the shapes real tools print them.
pub fn leaky_text() -> String {
    format!(
        r#"failed: {{"AccessKeyId":"{AKID}","SecretAccessKey":"{SECRET}","SessionToken":"{TOKEN}","TokenValue":"{TOKEN_VALUE}"}}"#
    )
}

static STUB: OnceLock<PathBuf> = OnceLock::new();

pub fn stub_path() -> PathBuf {
    STUB.get_or_init(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "-p", "stub-plugin", "--quiet"])
            .status()
            .expect("run cargo build for stub-plugin");
        assert!(status.success(), "stub-plugin build failed");
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        let p = target
            .join("debug")
            .join(format!("stub-plugin{}", std::env::consts::EXE_SUFFIX));
        assert!(p.exists(), "stub missing at {}", p.display());
        p
    })
    .clone()
}

pub fn temp_dir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("spiceconex-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Concatenate every file under `dir` (audit and diagnostic files).
pub fn read_dir_text(dir: &Path) -> String {
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.path().is_file() {
            out.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
        }
    }
    out
}

/// A small runtime. `tokio::test` does not compile here: the crate named `core` shadows std's.
pub fn run<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}
