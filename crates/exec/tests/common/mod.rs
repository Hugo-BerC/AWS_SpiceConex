//! Locates (building if needed) the stub plugin binary.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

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

pub fn free_port() -> u16 {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    l.local_addr().expect("addr").port()
}
