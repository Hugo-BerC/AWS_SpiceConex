//! Display structs for the Run Command commands (docs/10 section 6, spec run-command design 6).
//! Built from the core display types (`PlanView`, `RunView`, `OutputView`), never from a plan's
//! request or a credential. Text that came from AWS is redacted again here, so a new field cannot
//! skip the one redaction function. Script text and parameter values are the user's own input and
//! are shown in full (the review screen exists for that), but the backend never writes them down.
use serde::{Deserialize, Serialize};
use spice_core::domain::remote_exec::{
    DocumentClass, ExcludeReason, InvocationState, ModeStatus, PlanView, RunState,
};
use spice_core::redact::redact;
use spice_core::services::remote_exec::{NodeRow, OutputView, RunView};
use ts_rs::TS;

fn small(n: i64) -> u32 {
    u32::try_from(n.max(0)).unwrap_or(u32::MAX)
}

/// State of execute mode for the current context. `seconds_left` is 0 when off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ExecModeDto {
    pub on: bool,
    pub seconds_left: u32,
}

impl From<ModeStatus> for ExecModeDto {
    fn from(m: ModeStatus) -> Self {
        match m {
            ModeStatus::Off => Self {
                on: false,
                seconds_left: 0,
            },
            ModeStatus::On { seconds_left } => Self {
                on: true,
                seconds_left: small(seconds_left),
            },
        }
    }
}

/// What the plan form sends. `document` is `shell` or `powershell`, never a document name.
/// A limit left out takes the backend default (5, 0 and 600).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PlanRequest {
    pub document: String,
    pub node_ids: Vec<String>,
    pub commands: String,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}

/// The patch form (`AWS-RunPatchBaseline`). `operation` is `Scan` or `Install`, `reboot_option`
/// is `RebootIfNeeded` or `NoReboot`. The two overrides are optional text. No document name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PatchPlanRequest {
    pub node_ids: Vec<String>,
    pub operation: String,
    pub reboot_option: String,
    pub install_override_list: Option<String>,
    pub baseline_override: Option<String>,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}
/// "Any document" (ADR-0014 amendment 2): a Command document by name or ARN as the list gave it,
/// a version choice, targets, parameters as typed text (blank means the document default) and the
/// Run Command limits.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct DocumentPlanRequest {
    pub document: String,
    pub version: String,
    pub node_ids: Vec<String>,
    pub parameters: Vec<crate::automation_dto::AutomationParamInput>,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ParamDto {
    pub name: String,
    pub values: Vec<String>,
    pub redacted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PlanTargetDto {
    pub id: String,
    pub name: Option<String>,
    pub platform: String,
    pub ping_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ExcludedTargetDto {
    pub id: String,
    /// `not_managed`, `not_online`, `platform_mismatch` or `preset_platform` (the preset is Linux only).
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct LimitsDto {
    pub max_concurrency: u32,
    pub max_errors: u32,
    pub timeout_seconds: u32,
}

/// The review model of a stored plan. Every field the review screen shows is here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PlanDto {
    pub plan_id: String,
    pub account_id: String,
    pub region: String,
    pub principal_arn: String,
    pub production: bool,
    pub matched_pattern: Option<String>,
    pub document_name: String,
    pub document_owner: String,
    pub document_version: String,
    pub document_hash: String,
    pub document_hash_type: String,
    pub platform_types: Vec<String>,
    /// `ReadOnly`, `ArbitraryCode`, `Mutating` or `Unknown`.
    pub effect_class: String,
    pub parameters: Vec<ParamDto>,
    pub targets: Vec<PlanTargetDto>,
    pub excluded: Vec<ExcludedTargetDto>,
    pub limits: LimitsDto,
    pub comment: String,
    pub expires_in_seconds: u32,
    pub delivery_timeout_text: String,
    pub cancel_text: String,
    pub cloudtrail_note: String,
    /// Set for a connectivity check: the preset id, script hash and decoded rows.
    pub preset: Option<crate::connectivity_dto::PresetDto>,
}

fn class_name(c: DocumentClass) -> &'static str {
    match c {
        DocumentClass::ReadOnly => "ReadOnly",
        DocumentClass::ArbitraryCode => "ArbitraryCode",
        DocumentClass::Mutating => "Mutating",
        DocumentClass::Unknown => "Unknown",
    }
}

fn reason_name(r: ExcludeReason) -> &'static str {
    match r {
        ExcludeReason::NotManaged => "not_managed",
        ExcludeReason::NotOnline => "not_online",
        ExcludeReason::PlatformMismatch => "platform_mismatch",
        ExcludeReason::PresetPlatform => "preset_platform",
    }
}

impl From<&PlanView> for PlanDto {
    fn from(p: &PlanView) -> Self {
        Self {
            plan_id: p.plan_id.clone(),
            account_id: p.account_id.clone(),
            region: p.region.clone(),
            principal_arn: spice_core::redact::redact_name(&p.principal_arn),
            production: p.production,
            matched_pattern: p.matched_pattern.as_deref().map(redact),
            document_name: p.document_name.clone(),
            document_owner: spice_core::redact::redact_name(&p.document_owner),
            document_version: spice_core::redact::redact_name(&p.document_version),
            // A document hash is 64 hex characters. The redactor reads that as a secret shape, and the
            // review must show it, so it is passed through as the service produced it.
            document_hash: p.document_hash.clone(),
            document_hash_type: spice_core::redact::redact_name(&p.document_hash_type),
            platform_types: p
                .platform_types
                .iter()
                .map(|t| spice_core::redact::redact_name(t))
                .collect(),
            effect_class: class_name(p.effect_class).to_owned(),
            parameters: p
                .parameters
                .iter()
                .map(|q| ParamDto {
                    name: q.name.clone(),
                    values: q.values.clone(),
                    redacted: q.redacted,
                })
                .collect(),
            targets: p
                .targets
                .iter()
                .map(|t| PlanTargetDto {
                    id: t.id.clone(),
                    name: t.name.as_deref().map(spice_core::redact::redact_name),
                    platform: spice_core::redact::redact_name(&t.platform),
                    ping_status: spice_core::redact::redact_name(&t.ping_status),
                })
                .collect(),
            excluded: p
                .excluded
                .iter()
                .map(|e| ExcludedTargetDto {
                    id: e.id.clone(),
                    reason: reason_name(e.reason).to_owned(),
                })
                .collect(),
            limits: LimitsDto {
                max_concurrency: p.limits.max_concurrency,
                max_errors: p.limits.max_errors,
                timeout_seconds: p.limits.timeout_seconds,
            },
            comment: p.comment.clone(),
            expires_in_seconds: small(p.expires_in_seconds),
            delivery_timeout_text: p.delivery_timeout_text.clone(),
            cancel_text: p.cancel_text.clone(),
            cloudtrail_note: p.cloudtrail_note.clone(),
            preset: p
                .preset
                .as_ref()
                .map(crate::connectivity_dto::PresetDto::from),
        }
    }
}

/// Normalised chip of an invocation: `ok`, `running`, `failed`, `cancelled` or `unknown`.
/// The AWS strings are always shown next to it.
pub(crate) fn chip(s: &InvocationState) -> &'static str {
    match s {
        InvocationState::Success => "ok",
        InvocationState::Pending
        | InvocationState::InProgress
        | InvocationState::Delayed
        | InvocationState::NotVisibleYet => "running",
        InvocationState::Cancelled => "cancelled",
        InvocationState::Failed
        | InvocationState::TimedOut
        | InvocationState::DeliveryTimedOut
        | InvocationState::Undeliverable
        | InvocationState::Terminated => "failed",
        InvocationState::Other(_) => "unknown",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NodeRowDto {
    pub id: String,
    pub name: Option<String>,
    pub chip: String,
    pub terminal: bool,
    pub not_visible_yet: bool,
    pub status: String,
    pub status_details: String,
}

impl From<&NodeRow> for NodeRowDto {
    fn from(n: &NodeRow) -> Self {
        Self {
            id: n.id.clone(),
            name: n.name.as_deref().map(spice_core::redact::redact_name),
            chip: chip(&n.state).to_owned(),
            terminal: n.state.is_terminal(),
            not_visible_yet: n.state == InvocationState::NotVisibleYet,
            status: spice_core::redact::redact_name(&n.status),
            status_details: redact(&n.status_details),
        }
    }
}

fn run_state_name(s: RunState) -> &'static str {
    match s {
        RunState::Sending => "Sending",
        RunState::Sent => "Sent",
        RunState::Monitoring => "Monitoring",
        RunState::CancelRequested => "CancelRequested",
        RunState::Finished => "Finished",
        RunState::OutcomeUnknown => "OutcomeUnknown",
        RunState::MonitoringStopped => "MonitoringStopped",
        RunState::MonitorError => "MonitorError",
    }
}

/// One Run Command run. The id is the plan id. States are the app's own words, the status
/// strings are AWS's, verbatim and redacted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CommandRunDto {
    pub run_id: String,
    pub state: String,
    pub command_id: Option<String>,
    pub document_name: String,
    pub comment: String,
    pub command_status: String,
    pub command_status_details: String,
    pub target_count: u32,
    pub completed_count: u32,
    pub error_count: u32,
    pub delivery_timed_out_count: u32,
    pub nodes: Vec<NodeRowDto>,
    pub calls: u32,
    pub next_poll_seconds: u32,
    pub denied_action: Option<crate::dto::DeniedActionDto>,
    pub notice: Option<String>,
    pub find_available: bool,
    pub cancel_text: String,
    /// Preset id of a connectivity run (for example connectivity-linux-v1), none otherwise.
    pub preset: Option<String>,
}

impl From<&RunView> for CommandRunDto {
    fn from(r: &RunView) -> Self {
        Self {
            run_id: r.run_id.clone(),
            state: run_state_name(r.state).to_owned(),
            command_id: r.command_id.as_deref().map(redact),
            document_name: r.document_name.clone(),
            comment: r.comment.clone(),
            command_status: redact(&r.command_status),
            command_status_details: redact(&r.command_status_details),
            target_count: r.target_count,
            completed_count: r.completed_count,
            error_count: r.error_count,
            delivery_timed_out_count: r.delivery_timed_out_count,
            nodes: r.nodes.iter().map(NodeRowDto::from).collect(),
            calls: r.calls,
            next_poll_seconds: small(r.next_poll_seconds),
            denied_action: r
                .denied_action
                .as_ref()
                .map(|d| crate::dto::DeniedActionDto {
                    action: spice_core::redact::redact_name(&d.action),
                    resource: d.resource.as_deref().map(redact),
                }),
            notice: r.notice.as_deref().map(redact),
            find_available: r.find_available,
            cancel_text: r.cancel_text.clone(),
            preset: r.preset.clone(),
        }
    }
}

/// Output of one node: cut at 24,000 and 8,000 characters and redacted by the service, and
/// redacted again here. Text only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct OutputDto {
    pub node_id: String,
    pub chip: String,
    pub status: String,
    pub status_details: String,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub not_visible_yet: bool,
}

impl From<&OutputView> for OutputDto {
    fn from(o: &OutputView) -> Self {
        Self {
            node_id: o.node_id.clone(),
            chip: chip(&o.state).to_owned(),
            status: spice_core::redact::redact_name(&o.status),
            status_details: redact(&o.status_details),
            stdout: redact(&o.stdout),
            stderr: redact(&o.stderr),
            stdout_truncated: o.stdout_truncated,
            stderr_truncated: o.stderr_truncated,
            not_visible_yet: o.not_visible_yet,
        }
    }
}
