//! Display models of the Commands history (read-only). Text is already redacted by the service:
//! names with `redact_name`, free text and node output with `redact`.
use crate::exec_dto::chip;
use serde::{Deserialize, Serialize};
use spice_core::services::remote_exec::{
    HistoryDetail, HistoryOutput, HistoryPage, HistoryRow, PatchSummary,
};
use ts_rs::TS;

/// Filters of the history list. Dates are Unix seconds (UTC). Every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct HistoryRequest {
    pub document: Option<String>,
    pub status: Option<String>,
    pub from_secs: Option<u32>,
    pub to_secs: Option<u32>,
    pub spiceconex_only: bool,
    pub next_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HistoryRowDto {
    pub command_id: String,
    pub document_name: String,
    pub preset: String,
    pub status: String,
    pub status_details: String,
    pub chip: String,
    pub requested_at: Option<String>,
    pub target_count: u32,
    pub completed_count: u32,
    pub error_count: u32,
    pub delivery_timed_out_count: u32,
    pub comment: String,
    pub origin: String,
    pub run_id: Option<String>,
}

impl From<&HistoryRow> for HistoryRowDto {
    fn from(r: &HistoryRow) -> Self {
        let chip = match r.status.as_str() {
            "Success" => "ok",
            "Pending" | "InProgress" | "Cancelling" => "running",
            "Cancelled" => "cancelled",
            "Failed" | "TimedOut" => "failed",
            _ => "unknown",
        };
        Self {
            command_id: r.command_id.clone(),
            document_name: r.document_name.clone(),
            preset: r.preset.clone(),
            status: r.status.clone(),
            status_details: r.status_details.clone(),
            chip: chip.to_owned(),
            requested_at: r.requested_at.clone(),
            target_count: r.target_count,
            completed_count: r.completed_count,
            error_count: r.error_count,
            delivery_timed_out_count: r.delivery_timed_out_count,
            comment: r.comment.clone(),
            origin: r.origin.clone(),
            run_id: r.run_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HistoryPageDto {
    pub items: Vec<HistoryRowDto>,
    pub next_token: Option<String>,
    pub hidden: u32,
}

impl From<&HistoryPage> for HistoryPageDto {
    fn from(p: &HistoryPage) -> Self {
        Self {
            items: p.items.iter().map(HistoryRowDto::from).collect(),
            next_token: p.next_token.clone(),
            hidden: p.hidden,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HistoryNodeDto {
    pub node_id: String,
    pub chip: String,
    pub status: String,
    pub status_details: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HistoryParamDto {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HistoryDetailDto {
    pub row: HistoryRowDto,
    pub parameters: Vec<HistoryParamDto>,
    pub nodes: Vec<HistoryNodeDto>,
    pub nodes_truncated: bool,
}

impl From<&HistoryDetail> for HistoryDetailDto {
    fn from(d: &HistoryDetail) -> Self {
        Self {
            row: HistoryRowDto::from(&d.row),
            parameters: d
                .parameters
                .iter()
                .map(|(name, value)| HistoryParamDto {
                    name: name.clone(),
                    value: value.clone(),
                })
                .collect(),
            nodes: d
                .nodes
                .iter()
                .map(|n| HistoryNodeDto {
                    node_id: n.node_id.clone(),
                    chip: chip(&n.state).to_owned(),
                    status: n.status.clone(),
                    status_details: n.status_details.clone(),
                })
                .collect(),
            nodes_truncated: d.nodes_truncated,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PatchSummaryDto {
    pub installed: Option<u32>,
    pub missing: Option<u32>,
    pub failed: Option<u32>,
    pub reboot: Option<bool>,
}

impl From<&PatchSummary> for PatchSummaryDto {
    fn from(p: &PatchSummary) -> Self {
        Self {
            installed: p.installed,
            missing: p.missing,
            failed: p.failed,
            reboot: p.reboot,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HistoryOutputDto {
    pub node_id: String,
    pub status: String,
    pub status_details: String,
    pub response_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub patch: Option<PatchSummaryDto>,
}

impl From<&HistoryOutput> for HistoryOutputDto {
    fn from(o: &HistoryOutput) -> Self {
        Self {
            node_id: o.node_id.clone(),
            status: o.status.clone(),
            status_details: o.status_details.clone(),
            response_code: o.response_code,
            stdout: o.stdout.clone(),
            stderr: o.stderr.clone(),
            stdout_truncated: o.stdout_truncated,
            stderr_truncated: o.stderr_truncated,
            patch: o.patch.as_ref().map(PatchSummaryDto::from),
        }
    }
}
