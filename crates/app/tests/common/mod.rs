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
/// Token inside the fake StartSession response (spice_core::fakes::CANARY_START_SESSION_TOKEN).
pub const START_TOKEN: &str = "canary-start-session-token-0001";

pub fn canaries() -> [&'static str; 5] {
    [AKID, SECRET, TOKEN, TOKEN_VALUE, START_TOKEN]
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

/// Wired services over fakes for AWS, the real audit file, the real plugin host (stub) and real
/// sockets. Dropping it drops every plugin handle, which kills the stub processes.
pub mod m3 {
    use super::{stub_path, temp_dir};
    use app::compose::{wire, Runtime};
    use exec::{ExecHost, TcpPortProbe};
    use spice_core::domain::fleet_inputs::SsmInstance;
    use spice_core::domain::patterns::ContextPatterns;
    use spice_core::domain::readiness::PingStatus;
    use spice_core::fakes::{FakeAws, FakeClock, FakeCredentials, FakeToolProbe};
    use spice_core::ports::{Identity, ProfileInfo, ProfileKind};
    use std::path::PathBuf;
    use std::sync::Arc;
    use store::FileAuditSink;
    use time::OffsetDateTime;

    pub type Rt = Runtime<
        FakeAws,
        FakeCredentials,
        FileAuditSink,
        FakeClock,
        ExecHost,
        TcpPortProbe,
        FakeToolProbe,
    >;

    pub struct M3 {
        pub rt: Rt,
        pub aws: Arc<FakeAws>,
        pub clock: Arc<FakeClock>,
        pub sink: Arc<FileAuditSink>,
        pub dir: PathBuf,
    }

    pub fn node(i: usize) -> String {
        format!("i-{i:017x}")
    }

    /// `extra_env` carries the stub knobs (`STUB_MODE`, `STUB_STDERR_CANARY`, `STUB_ARGV_LOG`).
    pub fn build(name: &str, nodes: usize, extra_env: Vec<(String, String)>) -> M3 {
        build_with(name, nodes, extra_env, |_| {})
    }
    /// Like `build`, with a hook to change the fake AWS backend before it is shared.
    pub fn build_with(
        name: &str,
        nodes: usize,
        extra_env: Vec<(String, String)>,
        customize: impl FnOnce(&mut FakeAws),
    ) -> M3 {
        let dir = temp_dir(name);
        let mut aws = FakeAws::new(Identity {
            account_id: "123456789012".to_owned(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
        });
        aws.ssm_pages = vec![(0..nodes)
            .map(|i| SsmInstance {
                id: node(i),
                ping: PingStatus::Online,
                agent_version: None,
                platform: None,
                computer_name: Some(format!("web-{i}")),
                ip_address: None,
                ..Default::default()
            })
            .collect()];
        customize(&mut aws);
        let aws = Arc::new(aws);
        let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
            name: "dev".to_owned(),
            kind: ProfileKind::Sso,
        }]));
        let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
        let sink = Arc::new(FileAuditSink::open(dir.join("audit")).unwrap());
        let host = ExecHost::new()
            .with_plugin_path(stub_path())
            .with_extra_env(extra_env);
        let rt = wire(
            aws.clone(),
            creds,
            sink.clone(),
            clock.clone(),
            Arc::new(host),
            Arc::new(TcpPortProbe),
            Arc::new(FakeToolProbe::all_ok()),
            ContextPatterns::default(),
        );
        M3 {
            rt,
            aws,
            clock,
            sink,
            dir,
        }
    }

    impl M3 {
        /// Select the context and load the fleet.
        pub async fn ready(&self) {
            self.rt
                .context
                .select_context("dev", "us-east-1")
                .await
                .unwrap();
            self.rt.fleet.load(&self.rt.context).await.unwrap().unwrap();
        }
    }
}
