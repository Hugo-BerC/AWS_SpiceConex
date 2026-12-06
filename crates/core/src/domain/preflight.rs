//! Preflight model: tool versions, minimums and findings (docs/10 section 7, MVP criterion 11).
//! Pure data. The app never downloads or installs anything: it only reports and links.
use super::tunnel::TunnelMode;
use crate::error::AppError;
use serde::Serialize;
use std::cmp::Ordering;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

/// Install page for the AWS CLI. Shown as text, never opened automatically.
pub const AWS_CLI_INSTALL_URL: &str =
    "https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html";
/// Install page for the Session Manager plugin.
pub const PLUGIN_INSTALL_URL: &str =
    "https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html";

/// Dotted numeric version such as `2.9.0` or `1.2.764.0`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolVersion(Vec<u64>);

impl ToolVersion {
    pub const fn new_const<const N: usize>(parts: [u64; N]) -> ToolVersionConst<N> {
        ToolVersionConst(parts)
    }

    /// Build from parts. Used for constants and tests.
    pub fn from_parts(parts: &[u64]) -> Self {
        Self(parts.to_vec())
    }

    /// Find the first dotted number in `text`. Accepts `aws-cli/2.15.0 Python/3.11 ...` and a
    /// bare `1.2.764.0`. Returns `None` when no `N.N` run exists.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_digit() {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                let parts: Option<Vec<u64>> = text[start..i]
                    .trim_end_matches('.')
                    .split('.')
                    .map(|p| p.parse::<u64>().ok())
                    .collect();
                if let Some(parts) = parts {
                    if parts.len() >= 2 {
                        return Some(Self(parts));
                    }
                }
            } else {
                i += 1;
            }
        }
        None
    }

    pub fn parts(&self) -> &[u64] {
        &self.0
    }
}

/// A compile-time version, converted with `.version()`.
#[derive(Debug, Clone, Copy)]
pub struct ToolVersionConst<const N: usize>(pub [u64; N]);

impl<const N: usize> ToolVersionConst<N> {
    pub fn version(&self) -> ToolVersion {
        ToolVersion::from_parts(&self.0)
    }
}

impl PartialOrd for ToolVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ToolVersion {
    /// Missing trailing parts count as zero, so `2.9` equals `2.9.0`.
    fn cmp(&self, other: &Self) -> Ordering {
        let n = self.0.len().max(other.0.len());
        for i in 0..n {
            let a = self.0.get(i).copied().unwrap_or(0);
            let b = other.0.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => {}
                o => return o,
            }
        }
        Ordering::Equal
    }
}

impl fmt::Display for ToolVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s: Vec<String> = self.0.iter().map(u64::to_string).collect();
        f.write_str(&s.join("."))
    }
}

/// Minimum AWS CLI (`aws configure export-credentials` exists since 2.9.0).
pub const MIN_AWS_CLI: ToolVersionConst<3> = ToolVersion::new_const([2, 9, 0]);
/// Minimum Session Manager plugin (docs/09 section 8).
pub const MIN_PLUGIN: ToolVersionConst<4> = ToolVersion::new_const([1, 2, 764, 0]);
/// Minimum SSM Agent for port forwarding.
pub const AGENT_MIN_PORT_FORWARD: ToolVersionConst<4> = ToolVersion::new_const([3, 0, 222, 0]);
/// Minimum SSM Agent for forwarding to a remote host.
pub const AGENT_MIN_REMOTE_HOST: ToolVersionConst<4> = ToolVersion::new_const([3, 1, 1374, 0]);

/// A local tool the app depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Tool {
    AwsCli,
    Plugin,
}

impl Tool {
    pub fn install_url(self) -> &'static str {
        match self {
            Self::AwsCli => AWS_CLI_INSTALL_URL,
            Self::Plugin => PLUGIN_INSTALL_URL,
        }
    }
    pub fn minimum(self) -> ToolVersion {
        match self {
            Self::AwsCli => MIN_AWS_CLI.version(),
            Self::Plugin => MIN_PLUGIN.version(),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::AwsCli => "AWS CLI",
            Self::Plugin => "Session Manager plugin",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum FindingKind {
    /// The binary was not found or could not run.
    Missing,
    /// Found, but below the minimum.
    TooOld { found: String, min: String },
    /// Ran, but the output has no version number.
    Unparseable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreflightFinding {
    pub tool: Tool,
    pub kind: FindingKind,
    pub install_url: &'static str,
}

impl PreflightFinding {
    /// One-line text for logs and the UI. Contains no tool output.
    pub fn message(&self) -> String {
        match &self.kind {
            FindingKind::Missing => format!("{} was not found", self.tool.label()),
            FindingKind::TooOld { found, min } => {
                format!("{} {found} is older than {min}", self.tool.label())
            }
            FindingKind::Unparseable => {
                format!("The {} version could not be read", self.tool.label())
            }
        }
    }
}

/// Check one tool's `--version` output (or its absence) against the minimum.
/// Returns the parsed version and the finding, if any.
pub fn check_tool(
    tool: Tool,
    output: Result<&str, ()>,
) -> (Option<ToolVersion>, Option<PreflightFinding>) {
    let finding = |kind| PreflightFinding {
        tool,
        kind,
        install_url: tool.install_url(),
    };
    let Ok(text) = output else {
        return (None, Some(finding(FindingKind::Missing)));
    };
    let Some(version) = ToolVersion::parse(text) else {
        return (None, Some(finding(FindingKind::Unparseable)));
    };
    let min = tool.minimum();
    if version < min {
        let f = finding(FindingKind::TooOld {
            found: version.to_string(),
            min: min.to_string(),
        });
        return (Some(version), Some(f));
    }
    (Some(version), None)
}

/// Result of both probes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct PreflightReport {
    pub findings: Vec<PreflightFinding>,
    pub cli_version: Option<String>,
    pub plugin_version: Option<String>,
}

impl PreflightReport {
    /// Connect actions (sessions, tunnels) are allowed only with no findings.
    pub fn connect_allowed(&self) -> bool {
        self.findings.is_empty()
    }
}

/// Warning text when a node's SSM Agent is below the minimum for `mode`. `None` when the agent
/// version is unknown (readiness shows that elsewhere) or new enough.
pub fn agent_warning(agent_version: &str, mode: TunnelMode) -> Option<String> {
    let version = ToolVersion::parse(agent_version)?;
    let min = match mode {
        TunnelMode::Port => AGENT_MIN_PORT_FORWARD.version(),
        TunnelMode::RemoteHost => AGENT_MIN_REMOTE_HOST.version(),
    };
    (version < min)
        .then(|| format!("SSM Agent {version} is older than {min}; this tunnel may fail"))
}

/// Shared switch between `PreflightService` and the connect services. Open until a preflight run
/// finds a problem. Cloning shares the state, so no generic parameter is needed on the services.
#[derive(Debug, Clone, Default)]
pub struct ConnectGate(Arc<Mutex<Option<String>>>);

impl ConnectGate {
    pub fn new() -> Self {
        Self::default()
    }
    fn state(&self) -> MutexGuard<'_, Option<String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Refuse connect actions with this reason.
    pub fn close(&self, reason: String) {
        *self.state() = Some(reason);
    }
    pub fn open(&self) {
        *self.state() = None;
    }
    /// `Unsupported` ("Preflight failed: ...") while closed. Checked before any AWS call or audit.
    pub fn check(&self) -> Result<(), AppError> {
        match self.state().as_deref() {
            None => Ok(()),
            Some(reason) => Err(AppError::unsupported(&format!(
                "Preflight failed: {reason}"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn check(tool: Tool, out: &str) -> Option<FindingKind> {
        check_tool(tool, Ok(out)).1.map(|f| f.kind)
    }

    #[test]
    fn cli_minimum_boundaries() {
        assert!(matches!(
            check(
                Tool::AwsCli,
                "aws-cli/2.8.9 Python/3.11.2 Linux/6 exe/x86_64"
            ),
            Some(FindingKind::TooOld { .. })
        ));
        assert_eq!(
            check(Tool::AwsCli, "aws-cli/2.9.0 Python/3.11 Windows/10"),
            None
        );
        assert_eq!(check(Tool::AwsCli, "aws-cli/2.15.0 Python/3.11.6"), None);
    }

    #[test]
    fn plugin_minimum_boundaries() {
        assert!(matches!(
            check(Tool::Plugin, "1.2.763.0"),
            Some(FindingKind::TooOld { .. })
        ));
        assert_eq!(check(Tool::Plugin, "1.2.764.0"), None);
        assert_eq!(check(Tool::Plugin, "1.2.896.0\n"), None);
    }

    #[test]
    fn garbage_and_missing() {
        assert_eq!(
            check(Tool::AwsCli, "garbage"),
            Some(FindingKind::Unparseable)
        );
        assert_eq!(check(Tool::Plugin, ""), Some(FindingKind::Unparseable));
        let (v, f) = check_tool(Tool::Plugin, Err(()));
        assert!(v.is_none());
        let f = f.expect("finding");
        assert_eq!(f.kind, FindingKind::Missing);
        assert_eq!(f.install_url, PLUGIN_INSTALL_URL);
    }

    #[test]
    fn too_old_names_versions_and_link() {
        let f = check_tool(Tool::AwsCli, Ok("aws-cli/2.8.9 Python/3.11"))
            .1
            .expect("finding");
        assert_eq!(
            f.kind,
            FindingKind::TooOld {
                found: "2.8.9".to_owned(),
                min: "2.9.0".to_owned()
            }
        );
        assert_eq!(f.install_url, AWS_CLI_INSTALL_URL);
        assert!(f.message().contains("2.8.9"));
    }

    #[test]
    fn version_ordering_ignores_trailing_zeros() {
        let a = ToolVersion::parse("2.9").expect("parse");
        assert_eq!(a.cmp(&MIN_AWS_CLI.version()), Ordering::Equal);
        assert!(ToolVersion::parse("2.10.0") > ToolVersion::parse("2.9.9"));
    }

    #[test]
    fn report_allows_connect_only_when_clean() {
        let mut r = PreflightReport::default();
        assert!(r.connect_allowed());
        r.findings
            .push(check_tool(Tool::Plugin, Err(())).1.expect("finding"));
        assert!(!r.connect_allowed());
    }

    #[test]
    fn agent_warning_boundaries() {
        let w = |v, m| agent_warning(v, m).is_some();
        assert!(w("3.0.221.0", TunnelMode::Port));
        assert!(!w("3.0.222.0", TunnelMode::Port));
        assert!(w("3.1.1373.0", TunnelMode::RemoteHost));
        assert!(!w("3.1.1374.0", TunnelMode::RemoteHost));
        assert!(!w("unknown", TunnelMode::Port));
    }
}
