//! Display structs for the UI contract (docs/10 section 6). Every type here is built from core
//! display types, never from `Credentials`, `Secret` or a `StartSession` response, and the
//! TypeScript types in `ui/src/generated/` are generated from them (`cargo test -p app dto`).
//! Text that came from AWS is already redacted by `AppError` and the services.
use serde::{Deserialize, Serialize};
use spice_core::domain::confirm::{ConfirmationPrompt, ConfirmationRequirement};
use spice_core::domain::context::Context;
use spice_core::domain::diagnose::{utc_text, Diagnosis, Headline};
use spice_core::domain::node::{Node, NodeKind};
use spice_core::domain::preflight::{FindingKind, PreflightFinding, PreflightReport, Tool};
use spice_core::domain::readiness::Readiness;
use spice_core::domain::session::{SessionRecord, SessionState};
use spice_core::domain::tunnel::{TunnelMode, TunnelState};
use spice_core::error::AppError;
use spice_core::ports::{ConfigFileState, ProfileInfo, ProfileKind, ProfileReport};
use spice_core::services::fleet::FleetSnapshot;
use spice_core::services::tunnel::TunnelView;
use std::collections::BTreeMap;
use store::{Favourite, Settings};
use ts_rs::TS;

use spice_core::redact::redact;
fn small(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ContextDto {
    pub profile: String,
    pub account_id: String,
    pub region: String,
    pub principal_arn: String,
    pub production: bool,
    pub read_only: bool,
    pub matched_pattern: Option<String>,
    pub demo: bool,
    pub generation: u32,
}

impl ContextDto {
    pub fn new(c: &Context, demo: bool) -> Self {
        Self {
            // A profile name is not a secret. The base64-run rule would mask a long name.
            profile: c.profile.as_str().to_owned(),
            account_id: c.account_id.clone(),
            region: c.region.as_str().to_owned(),
            principal_arn: spice_core::redact::redact_name(&c.principal_arn),
            production: c.production,
            read_only: c.read_only,
            matched_pattern: c.matched_pattern.as_deref().map(redact),
            demo,
            generation: small(c.generation.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ProfileDto {
    pub name: String,
    pub kind: String,
}

impl From<&ProfileInfo> for ProfileDto {
    fn from(p: &ProfileInfo) -> Self {
        let kind = match p.kind {
            ProfileKind::Sso => "sso",
            ProfileKind::Role => "role",
            ProfileKind::Static => "static",
            ProfileKind::Process => "process",
            ProfileKind::MfaUnsupported => "mfa-unsupported",
            ProfileKind::Unknown => "unknown",
        };
        Self {
            name: p.name.clone(),
            kind: kind.to_owned(),
        }
    }
}

/// A config section that was not offered as a profile. Fixed reason text, shortened header, no values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SkippedSectionDto {
    pub header: String,
    pub reason: String,
}
/// Answer of `list_profiles`: the profiles and how discovery went, so an empty list is explained.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ProfileListDto {
    pub profiles: Vec<ProfileDto>,
    /// The config path that was read, when one was resolved.
    pub source_path: Option<String>,
    /// `read`, `not_found`, `unreadable`, `no_path` or `builtin`.
    pub file_state: String,
    pub skipped: Vec<SkippedSectionDto>,
}
impl From<&ProfileReport> for ProfileListDto {
    fn from(r: &ProfileReport) -> Self {
        let state = match r.state {
            ConfigFileState::Read => "read",
            ConfigFileState::NotFound => "not_found",
            ConfigFileState::Unreadable => "unreadable",
            ConfigFileState::NoPath => "no_path",
            ConfigFileState::Builtin => "builtin",
        };
        Self {
            profiles: r.profiles.iter().map(ProfileDto::from).collect(),
            source_path: r.path.as_deref().map(spice_core::redact::redact_name),
            file_state: state.to_owned(),
            skipped: r
                .skipped
                .iter()
                .map(|s| SkippedSectionDto {
                    header: spice_core::redact::redact_name(&s.header),
                    reason: s.reason.text().to_owned(),
                })
                .collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NodeDto {
    pub id: String,
    pub kind: String,
    pub name: Option<String>,
    pub managed: bool,
    /// `Ready`, `NotReady` or `Unknown`.
    pub readiness: String,
    pub not_ready_cause: Option<String>,
    pub agent_version: Option<String>,
    pub platform: Option<String>,
    pub ip_address: Option<String>,
    pub ec2_state: Option<String>,
    #[ts(type = "Record<string, string>")]
    pub tags: BTreeMap<String, String>,
    pub cause_checklist: Vec<String>,
}

impl From<&Node> for NodeDto {
    fn from(n: &Node) -> Self {
        let (readiness, cause) = match n.readiness {
            Readiness::Ready => ("Ready", None),
            Readiness::Unknown => ("Unknown", None),
            Readiness::NotReady(c) => ("NotReady", Some(format!("{c:?}"))),
        };
        Self {
            id: n.id.clone(),
            kind: match n.kind {
                NodeKind::Ec2 => "Ec2",
                NodeKind::Hybrid => "Hybrid",
            }
            .to_owned(),
            name: n.name.as_deref().map(spice_core::redact::redact_name),
            managed: n.managed,
            readiness: readiness.to_owned(),
            not_ready_cause: cause,
            agent_version: n.agent_version.as_deref().map(redact),
            platform: n.platform.as_deref().map(redact),
            ip_address: n.ip_address.as_deref().map(redact),
            ec2_state: n
                .ec2
                .as_ref()
                .map(|e| spice_core::redact::redact_name(&e.state)),
            tags: n
                .ec2
                .as_ref()
                .map(|e| {
                    e.tags
                        .iter()
                        .map(|(k, v)| {
                            (
                                spice_core::redact::redact_name(k),
                                spice_core::redact::redact_name(v),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            cause_checklist: n
                .cause_checklist
                .iter()
                .map(|c| spice_core::redact::redact_name(c))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FleetWarningDto {
    pub action: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FleetDto {
    pub generation: u32,
    pub rows: Vec<NodeDto>,
    pub ssm_calls: u32,
    pub warnings: Vec<FleetWarningDto>,
}

impl From<&FleetSnapshot> for FleetDto {
    fn from(s: &FleetSnapshot) -> Self {
        Self {
            generation: small(s.generation.0),
            rows: s.rows.iter().map(NodeDto::from).collect(),
            ssm_calls: u32::try_from(s.ssm_calls).unwrap_or(u32::MAX),
            warnings: s
                .warnings
                .iter()
                .map(|w| FleetWarningDto {
                    action: w.action.clone(),
                    message: w.message.clone(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RunDto {
    pub run_id: String,
    /// `session` or `tunnel`.
    pub kind: String,
    pub node_id: String,
    pub state: String,
    /// `Failed` runs carry the reason in `state` (for example `Failed(EarlyExit)`).
    pub local_port: Option<u16>,
    pub remote_host: Option<String>,
    pub remote_port: Option<u16>,
    pub session_id: Option<String>,
    pub detail: Option<String>,
    pub profile: String,
    pub account_id: String,
    pub region: String,
    pub production: bool,
}

impl RunDto {
    pub fn session(r: &SessionRecord) -> Self {
        let state = match r.state {
            SessionState::Starting => "Starting",
            SessionState::Active => "Active",
            SessionState::Ending => "Ending",
            SessionState::Ended => "Ended",
            SessionState::Failed => "Failed",
        };
        Self {
            run_id: r.run_id.as_str().to_owned(),
            kind: "session".to_owned(),
            node_id: r.node_id.clone(),
            state: state.to_owned(),
            local_port: None,
            remote_host: None,
            remote_port: None,
            session_id: r.session_id.clone(),
            detail: None,
            profile: r.context.profile.as_str().to_owned(),
            account_id: r.context.account_id.clone(),
            region: r.context.region.as_str().to_owned(),
            production: r.context.production,
        }
    }

    pub fn tunnel(v: &TunnelView) -> Self {
        let r = &v.record;
        let state = match r.state {
            TunnelState::Starting => "Starting".to_owned(),
            TunnelState::Ready => "Ready".to_owned(),
            TunnelState::Ending => "Ending".to_owned(),
            TunnelState::Ended => "Ended".to_owned(),
            TunnelState::Failed(why) => format!("Failed({why:?})"),
        };
        Self {
            run_id: r.run_id.as_str().to_owned(),
            kind: "tunnel".to_owned(),
            node_id: r.spec.node_id().to_owned(),
            state,
            local_port: Some(r.local_port),
            remote_host: r.spec.remote_host().map(redact),
            remote_port: Some(r.spec.remote_port()),
            session_id: r.session_id.clone(),
            detail: v.detail.clone(),
            profile: r.context.profile.as_str().to_owned(),
            account_id: r.context.account_id.clone(),
            region: r.context.region.as_str().to_owned(),
            production: r.context.production,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConfirmationRequirementDto {
    /// `button` (counted, more than 3 nodes) or `production`. Both are answered by a button press.
    /// Read-only contexts never get a prompt: the command fails.
    pub kind: String,
    pub count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConfirmationPromptDto {
    pub account_id: String,
    pub region: String,
    pub principal_arn: String,
    pub targets: Vec<String>,
    pub operation: String,
    pub ports: Vec<u16>,
    pub matched_pattern: Option<String>,
    pub requirement: ConfirmationRequirementDto,
}

impl From<&ConfirmationPrompt> for ConfirmationPromptDto {
    fn from(p: &ConfirmationPrompt) -> Self {
        let requirement = match &p.requirement {
            ConfirmationRequirement::Production => ConfirmationRequirementDto {
                kind: "production".to_owned(),
                count: None,
            },
            ConfirmationRequirement::Button { count } => ConfirmationRequirementDto {
                kind: "button".to_owned(),
                count: Some(u32::try_from(*count).unwrap_or(u32::MAX)),
            },
            ConfirmationRequirement::None | ConfirmationRequirement::Refused => {
                ConfirmationRequirementDto {
                    kind: "button".to_owned(),
                    count: None,
                }
            }
        };
        Self {
            account_id: p.account_id.clone(),
            region: p.region.clone(),
            principal_arn: p.principal_arn.clone(),
            targets: p.targets.clone(),
            operation: p.operation.clone(),
            ports: p.ports.clone(),
            matched_pattern: p.matched_pattern.clone(),
            requirement,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConfirmationRequiredDto {
    pub token: String,
    pub prompt: ConfirmationPromptDto,
}

/// Result of `open_session`, `open_tunnel` and `confirm`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct OpenResultDto {
    pub runs: Vec<RunDto>,
    pub confirmation: Option<ConfirmationRequiredDto>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FindingDto {
    pub tool: String,
    /// `missing`, `too_old` or `unparseable`.
    pub kind: String,
    pub message: String,
    pub install_url: String,
}

impl From<&PreflightFinding> for FindingDto {
    fn from(f: &PreflightFinding) -> Self {
        let kind = match f.kind {
            FindingKind::Missing => "missing",
            FindingKind::TooOld { .. } => "too_old",
            FindingKind::Unparseable => "unparseable",
        };
        let tool = match f.tool {
            Tool::AwsCli => "aws_cli",
            Tool::Plugin => "plugin",
        };
        Self {
            tool: tool.to_owned(),
            kind: kind.to_owned(),
            message: f.message(),
            install_url: f.install_url.to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PreflightDto {
    pub findings: Vec<FindingDto>,
    pub cli_version: Option<String>,
    pub plugin_version: Option<String>,
    pub connect_allowed: bool,
}

impl From<&PreflightReport> for PreflightDto {
    fn from(r: &PreflightReport) -> Self {
        Self {
            findings: r.findings.iter().map(FindingDto::from).collect(),
            cli_version: r.cli_version.clone(),
            plugin_version: r.plugin_version.clone(),
            connect_allowed: r.connect_allowed(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DeniedActionDto {
    pub action: String,
    pub resource: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AppErrorDto {
    pub kind: String,
    pub user_message: String,
    pub detail_redacted: String,
    pub denied_action: Option<Box<DeniedActionDto>>,
    pub recoverable: bool,
}

impl From<AppError> for AppErrorDto {
    fn from(e: AppError) -> Self {
        Self {
            kind: format!("{:?}", e.kind),
            denied_action: e.denied_action().map(|d| {
                Box::new(DeniedActionDto {
                    action: d.action,
                    resource: d.resource,
                })
            }),
            user_message: e.user_message,
            detail_redacted: e.detail_redacted,
            recoverable: e.recoverable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SettingsDto {
    pub production_patterns: Vec<String>,
    pub read_only_patterns: Vec<String>,
    pub device_code: bool,
    pub aws_cli_path: Option<String>,
    pub plugin_path: Option<String>,
    pub refresh_minutes: u32,
    pub update_notice: bool,
    /// Sidebar groups the user collapsed.
    pub collapsed_groups: Vec<String>,
    /// True when the app was started in demo mode (`SPICECONEX_DEMO=1`). Not settable.
    pub demo_enabled: bool,
    /// True when no production or read-only pattern exists: the UI shows a one-time notice.
    pub patterns_empty: bool,
}

impl SettingsDto {
    pub fn new(s: &Settings, demo_enabled: bool) -> Self {
        Self {
            production_patterns: s.production_patterns.iter().map(|p| redact(p)).collect(),
            read_only_patterns: s.read_only_patterns.iter().map(|p| redact(p)).collect(),
            device_code: s.device_code,
            aws_cli_path: s
                .aws_cli_path
                .as_deref()
                .map(spice_core::redact::redact_name),
            plugin_path: s
                .plugin_path
                .as_deref()
                .map(spice_core::redact::redact_name),
            refresh_minutes: s.refresh_minutes,
            update_notice: s.update_notice,
            collapsed_groups: s.collapsed_groups.clone(),
            demo_enabled,
            patterns_empty: s.production_patterns.is_empty() && s.read_only_patterns.is_empty(),
        }
    }
}

/// Input of `set_settings`. Unknown keys are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsInput {
    pub production_patterns: Vec<String>,
    pub read_only_patterns: Vec<String>,
    pub device_code: bool,
    pub aws_cli_path: Option<String>,
    pub plugin_path: Option<String>,
    pub refresh_minutes: u32,
    pub update_notice: bool,
}

/// A tunnel definition as the UI sends it. Validated again by `TunnelSpec::new`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct TunnelRequest {
    pub node_id: String,
    /// `Port` or `RemoteHost`.
    pub mode: String,
    pub remote_host: Option<String>,
    pub remote_port: u32,
    /// `None` means Auto.
    pub local_port: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FavouriteDto {
    pub name: String,
    pub request: TunnelRequestOut,
}

/// A saved tunnel as shown. Same shape as `TunnelRequest`, serialised only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TunnelRequestOut {
    pub node_id: String,
    pub mode: String,
    pub remote_host: Option<String>,
    pub remote_port: u32,
    pub local_port: Option<u32>,
}

impl From<&Favourite> for FavouriteDto {
    fn from(f: &Favourite) -> Self {
        use spice_core::domain::tunnel::LocalPort;
        Self {
            name: spice_core::redact::redact_name(&f.name),
            request: TunnelRequestOut {
                node_id: f.spec.node_id().to_owned(),
                mode: match f.spec.mode() {
                    TunnelMode::Port => "Port",
                    TunnelMode::RemoteHost => "RemoteHost",
                }
                .to_owned(),
                remote_host: f.spec.remote_host().map(redact),
                remote_port: u32::from(f.spec.remote_port()),
                local_port: match f.spec.local_port() {
                    LocalPort::Auto => None,
                    LocalPort::Fixed(p) => Some(u32::from(p)),
                },
            },
        }
    }
}

/// Result of a local connection test of a running tunnel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TunnelTestDto {
    pub ok: bool,
    pub millis: u32,
    pub address: String,
    pub http_status: Option<String>,
    pub message: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AuditStatusDto {
    /// True when the audit log works. False means degraded: Access and Execute are refused.
    pub ok: bool,
    /// Redacted reason when ok is false.
    pub reason: Option<String>,
    /// The audit folder, for the archive confirmation.
    pub folder: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AuditVerifyDto {
    pub ok: bool,
    /// Index of the first bad record when `ok` is false.
    pub first_bad: Option<u32>,
}

/// Payload of the `terminal_data` event. `data` is base64 of the raw terminal bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TerminalDataEvent {
    pub run_id: String,
    pub data: String,
}

/// Exit code and redacted stderr of one CLI run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CliRunDto {
    pub exit_code: Option<i32>,
    pub detail: String,
}

/// Answer of `get_diagnostics`: the CLI the app uses and its last runs. Redacted, text only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DiagnosticsDto {
    pub aws_path: Option<String>,
    pub aws_version: Option<String>,
    pub config_path: Option<String>,
    pub configure_list: Vec<String>,
    pub last_list_profiles: Option<CliRunDto>,
    pub last_sso_login: Option<CliRunDto>,
}

impl From<&spice_core::ports::CliDiagnostics> for DiagnosticsDto {
    fn from(d: &spice_core::ports::CliDiagnostics) -> Self {
        let run = |r: &spice_core::ports::CliRunInfo| CliRunDto {
            exit_code: r.exit_code,
            detail: redact(&r.detail),
        };
        Self {
            aws_path: d.aws_path.as_deref().map(spice_core::redact::redact_name),
            aws_version: d.aws_version.as_deref().map(redact),
            config_path: d
                .config_path
                .as_deref()
                .map(spice_core::redact::redact_name),
            configure_list: d.configure_list.iter().map(|l| redact(l)).collect(),
            last_list_profiles: d.last_list_profiles.as_ref().map(run),
            last_sso_login: d.last_sso_login.as_ref().map(run),
        }
    }
}

/// One line of the Log panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct LogEntryDto {
    pub seq: u32,
    /// `HH:MM:SS` UTC.
    pub time: String,
    pub level: String,
    pub source: String,
    pub text: String,
}

/// Answer of `read_log`: entries newer than the caller's last `seq`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct LogDto {
    pub entries: Vec<LogEntryDto>,
}

impl LogDto {
    pub fn since(after: u32) -> Self {
        Self {
            entries: spice_core::applog::global()
                .since(u64::from(after))
                .into_iter()
                .map(|e| LogEntryDto {
                    seq: small(e.seq),
                    time: {
                        let s = (e.at_ms / 1000) % 86_400;
                        format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
                    },
                    level: e.level.as_str().to_owned(),
                    source: redact(&e.source),
                    text: redact(&e.text),
                })
                .collect(),
        }
    }
}

/// Payload of the `signin_progress` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SigninProgressEvent {
    /// `started`, `finished`, `failed` or `cancelled`.
    pub state: String,
}

/// Names of the events the backend emits (docs/10 section 6).
pub const EVENT_NAMES: [&str; 7] = [
    "context_changed",
    "fleet_loaded",
    "run_state_changed",
    "terminal_data",
    "signin_progress",
    "warning",
    "quit_requested",
];

/// Base64 (standard alphabet, padded) of terminal bytes.
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        let idx = |shift: u32| char::from(T[((n >> shift) & 63) as usize]);
        out.push(idx(18));
        out.push(idx(12));
        out.push(if c.len() > 1 { idx(6) } else { '=' });
        out.push(if c.len() > 2 { idx(0) } else { '=' });
    }
    out
}

/// Longest evidence value sent to the UI, in characters, ellipsis included.
pub const MAX_EVIDENCE_CHARS: usize = 200;

/// Redact, strip control characters and bound one evidence value. Redaction runs first so a secret
/// cut in half by the length limit cannot slip through.
pub fn bound_evidence(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let redacted = redact(&clean);
    if redacted.chars().count() <= MAX_EVIDENCE_CHARS {
        return redacted;
    }
    let mut cut: String = redacted.chars().take(MAX_EVIDENCE_CHARS - 1).collect();
    cut.push('\u{2026}');
    cut
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EvidenceDto {
    pub label: String,
    /// The only field that holds AWS-supplied text. Redacted and bounded.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DiagnosisFindingDto {
    /// `ssm_read`, `managed_listing`, `ec2_state`, `ping`, `agent_version`, `instance_profile`,
    /// `hybrid_scope` or `start_permission`.
    pub check: String,
    /// `Problem`, `Clear`, `Unknown` or `Note`.
    pub status: String,
    /// Stable message code from the closed table.
    pub code: String,
    pub message: String,
    pub why_unknown: Option<String>,
    pub evidence: Vec<EvidenceDto>,
    /// One of the fixed documentation links.
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HeadlineDto {
    /// `NodeIsReady`, `ProblemsFound` or `NothingFoundInLoadedData`.
    pub kind: String,
    pub problems: u32,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DiagnosisDto {
    pub node_id: String,
    /// When the fleet was loaded, UTC, as `YYYY-MM-DD HH:MM`.
    pub loaded_at: String,
    pub headline: HeadlineDto,
    pub findings: Vec<DiagnosisFindingDto>,
    pub not_checked: Vec<String>,
}

impl From<&Diagnosis> for DiagnosisDto {
    /// The single exit of diagnosis text to the UI: sentences come from the closed table, and
    /// every evidence value is redacted and bounded here.
    fn from(d: &Diagnosis) -> Self {
        let (kind, problems) = match d.headline {
            Headline::NodeIsReady => ("NodeIsReady", 0),
            Headline::ProblemsFound(n) => ("ProblemsFound", small(n as u64)),
            Headline::NothingFoundInLoadedData => ("NothingFoundInLoadedData", 0),
        };
        Self {
            node_id: d.node_id.clone(),
            loaded_at: utc_text(d.loaded_at),
            headline: HeadlineDto {
                kind: kind.to_owned(),
                problems,
                message: d.headline.message().text().to_owned(),
            },
            findings: d
                .findings
                .iter()
                .map(|f| DiagnosisFindingDto {
                    check: f.check.code().to_owned(),
                    status: format!("{:?}", f.status),
                    code: f.message.code().to_owned(),
                    message: f.message.text().to_owned(),
                    why_unknown: f.why_unknown.map(|w| w.text().to_owned()),
                    evidence: f
                        .evidence
                        .iter()
                        .map(|(l, v)| EvidenceDto {
                            label: l.text().to_owned(),
                            value: bound_evidence(v),
                        })
                        .collect(),
                    link: f.link.map(|l| l.url().to_owned()),
                })
                .collect(),
            not_checked: d.not_checked.iter().map(|m| m.text().to_owned()).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (i, o) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(i.as_bytes()), o);
        }
    }
    #[test]
    fn profile_list_dto_redacts_path_and_headers_and_uses_fixed_reasons() {
        use spice_core::ports::{SkipReason, SkippedSection};
        let report = ProfileReport {
            path: Some("/Users/test/AKIACANARY0000000001/.aws/config".to_owned()),
            state: ConfigFileState::Read,
            profiles: vec![ProfileInfo {
                name: "dev".to_owned(),
                kind: ProfileKind::Sso,
            }],
            skipped: vec![SkippedSection {
                header: "[x AKIACANARY0000000001]".to_owned(),
                reason: SkipReason::UnknownSection,
            }],
        };
        let dto = ProfileListDto::from(&report);
        assert_eq!(dto.file_state, "read");
        assert_eq!(dto.profiles.len(), 1);
        assert_eq!(dto.skipped[0].reason, SkipReason::UnknownSection.text());
        let dump = format!("{dto:?}");
        assert!(!dump.contains("AKIACANARY0000000001"), "{dump}");
    }
}
