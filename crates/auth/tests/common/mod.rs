//! Locates (building if needed) the stub binary used as a fake `aws`.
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

pub fn temp_dir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("spiceconex-auth-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Runs a future on a small runtime. `tokio::test` is not usable here: the workspace crate named `core`
/// shadows the standard `core` in macro expansions.
pub fn run<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}
