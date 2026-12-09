//! Display structs of the connectivity check preset (spec connectivity-preset, ADR-0015).
//! The request has no field for script text, document or Run Command parameters: the backend
//! builds the command from validated rows. Text that came from a node is redacted again here.
use crate::exec_dto::chip;
use serde::{Deserialize, Serialize};
use spice_core::domain::connectivity::{
    ConnectivityResult, FIXED_SCRIPT_TEXT, PRESET_EFFECT_TEXT, REPORTED_BY_NODE_TEXT,
    TOOL_MISSING_TEXT,
};
use spice_core::domain::remote_exec::PresetView;
use spice_core::redact::redact;
use spice_core::services::remote_exec::ConnectivityNodeResult;
use ts_rs::TS;

/// One row of the form. `port` is a `u16`: a string, a float, a negative number or `null` does
/// not deserialise, and 0 is refused by the domain constructor.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ConnectivityRowDto {
    pub host: String,
    pub port: u16,
}

/// What the connectivity form sends. A limit left out takes the Run Command default.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ConnectivityPlanRequest {
    pub node_ids: Vec<String>,
    pub rows: Vec<ConnectivityRowDto>,
    pub max_concurrency: Option<u32>,
    pub max_errors: Option<u32>,
    pub timeout_seconds: Option<u32>,
}

/// Preset block of the review: version, pinned hash and the decoded rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PresetDto {
    pub id: String,
    pub script_sha256: String,
    pub rows: Vec<ConnectivityRowDto>,
    pub fixed_script_text: String,
    pub effect_text: String,
}

impl From<&PresetView> for PresetDto {
    fn from(p: &PresetView) -> Self {
        Self {
            id: p.id.clone(),
            // A SHA-256 is 64 hex characters, which the redactor reads as a secret shape.
            script_sha256: p.script_sha256.clone(),
            // Rows were validated against a closed character set, so there is nothing to redact.
            rows: p
                .rows
                .iter()
                .map(|(h, port)| ConnectivityRowDto {
                    host: h.clone(),
                    port: *port,
                })
                .collect(),
            fixed_script_text: FIXED_SCRIPT_TEXT.to_owned(),
            effect_text: PRESET_EFFECT_TEXT.to_owned(),
        }
    }
}

/// One cell of the results table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConnectivityCellDto {
    pub index: u32,
    /// `OK`, `TIMEOUT`, `REFUSED`, `UNREACHABLE`, `NO_RESULT` or `UNKNOWN`.
    pub kind: String,
    pub detail: Option<String>,
    /// Fixed text of what the kind says. Not from the node.
    pub meaning: String,
}

impl From<&ConnectivityResult> for ConnectivityCellDto {
    fn from(r: &ConnectivityResult) -> Self {
        Self {
            index: u32::try_from(r.index).unwrap_or(u32::MAX),
            kind: r.kind.label().to_owned(),
            detail: r.detail.as_deref().map(redact),
            meaning: r.kind.meaning().to_owned(),
        }
    }
}

/// Results of one node: one cell per row, the node's status as AWS returned it, and the raw
/// output as text. All fixed texts come from the backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConnectivityResultDto {
    pub node_id: String,
    pub chip: String,
    pub status: String,
    pub status_details: String,
    pub not_visible_yet: bool,
    pub tool: Option<String>,
    pub tool_missing: bool,
    pub tool_missing_text: String,
    pub reported_by_node_text: String,
    pub truncated: bool,
    pub results: Vec<ConnectivityCellDto>,
    pub raw_stdout: String,
    pub raw_stderr: String,
}

impl From<&ConnectivityNodeResult> for ConnectivityResultDto {
    fn from(r: &ConnectivityNodeResult) -> Self {
        Self {
            node_id: r.node_id.clone(),
            chip: chip(&r.state).to_owned(),
            status: redact(&r.status),
            status_details: redact(&r.status_details),
            not_visible_yet: r.not_visible_yet,
            tool: r.tool.clone(),
            tool_missing: r.tool_missing,
            tool_missing_text: TOOL_MISSING_TEXT.to_owned(),
            reported_by_node_text: REPORTED_BY_NODE_TEXT.to_owned(),
            truncated: r.truncated,
            results: r.results.iter().map(ConnectivityCellDto::from).collect(),
            raw_stdout: redact(&r.raw_stdout),
            raw_stderr: redact(&r.raw_stderr),
        }
    }
}
