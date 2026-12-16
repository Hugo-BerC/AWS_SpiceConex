//! Command history (read-only): `ListCommands` pages, one command with its nodes, and the output
//! of one node. Nothing here sends, cancels or changes AWS state. Names go through `redact_name`,
//! free text and node output through `redact`.
use super::{no_context, RemoteExecService};
use crate::domain::automation::{validate_document_name, validate_page_token};
use crate::domain::connectivity::strip_display_controls;
use crate::domain::remote_exec::{
    classify_invocation, COMMENT_PREFIX, POLL_MAX_INVOCATION_PAGES, STDERR_LIMIT, STDOUT_LIMIT,
};
use crate::error::AppError;
use crate::ports::{AuditSink, AwsApi, Clock, CommandInfo, CredentialSource, ListCommandsRequest};
use crate::redact::{redact, redact_name};
use serde::Serialize;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// Statuses `ListCommands` accepts as a filter.
pub const HISTORY_STATUSES: &[&str] = &[
    "Pending",
    "InProgress",
    "Success",
    "Cancelled",
    "Failed",
    "TimedOut",
    "Cancelling",
];

/// Filters of the list. All are optional. `spiceconex_only` is applied to the page after AWS
/// returns it, because `ListCommands` has no filter for the comment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryFilter {
    pub document: Option<String>,
    pub status: Option<String>,
    pub from: Option<OffsetDateTime>,
    pub to: Option<OffsetDateTime>,
    pub spiceconex_only: bool,
    pub next_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryRow {
    pub command_id: String,
    pub document_name: String,
    /// `patch`, `connectivity` or `none`, from the document name or a run of this session.
    pub preset: String,
    pub status: String,
    pub status_details: String,
    /// RFC 3339, UTC.
    pub requested_at: Option<String>,
    pub target_count: u32,
    pub completed_count: u32,
    pub error_count: u32,
    pub delivery_timed_out_count: u32,
    pub comment: String,
    /// `spiceconex` when the comment carries the marker, else `other`. `ListCommands` does not
    /// say who sent a command, so this is the only origin the app can state.
    pub origin: String,
    /// Run of this session that sent the command, if any.
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryPage {
    pub items: Vec<HistoryRow>,
    pub next_token: Option<String>,
    /// Rows the origin filter dropped from this page.
    pub hidden: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryNode {
    pub node_id: String,
    pub status: String,
    pub status_details: String,
    pub state: crate::domain::remote_exec::InvocationState,
}

/// A parameter value. An S3 URI or an ARN is an identifier, not free text: it keeps its readable
/// path (`redact_name`). Anything else is free text and goes through `redact`.
fn param_value(v: &str) -> String {
    let t = v.trim();
    let identifier =
        !t.contains(char::is_whitespace) && (t.starts_with("s3://") || t.starts_with("arn:"));
    if identifier {
        redact_name(t)
    } else {
        redact(v)
    }
}

#[cfg(test)]
mod param_tests {
    use super::param_value;

    #[test]
    fn s3_uri_and_arn_stay_readable_free_text_is_redacted() {
        assert_eq!(
            param_value("s3://my-bucket/baselines/override.json"),
            "s3://my-bucket/baselines/override.json"
        );
        assert!(param_value("arn:aws:s3:::my-bucket/x.json").starts_with("arn:aws:s3"));
        assert!(!param_value("note AKIAABCDEFGHIJKLMNOP here").contains("AKIAABCDEFGHIJKLMNOP"));
        assert!(!param_value("s3://b/k AKIAABCDEFGHIJKLMNOP").contains("AKIAABCDEFGHIJKLMNOP"));
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryDetail {
    pub row: HistoryRow,
    /// `(name, value)`, values redacted. Several values are joined with a newline.
    pub parameters: Vec<(String, String)>,
    pub nodes: Vec<HistoryNode>,
    pub nodes_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PatchSummary {
    pub installed: Option<u32>,
    pub missing: Option<u32>,
    pub failed: Option<u32>,
    /// `Some(true)` when the output says a reboot is needed or was done.
    pub reboot: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryOutput {
    pub node_id: String,
    pub status: String,
    pub status_details: String,
    pub response_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub patch: Option<PatchSummary>,
}

/// A command ID is 36 characters: hex digits and hyphens.
pub fn validate_command_id(id: &str) -> Result<(), AppError> {
    if id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        Ok(())
    } else {
        Err(AppError::validation("Unknown command ID"))
    }
}

fn rfc3339(t: Option<OffsetDateTime>) -> Option<String> {
    t.and_then(|t| t.format(&Rfc3339).ok())
}

fn preset_of(document: &str) -> &'static str {
    if document == "AWS-RunPatchBaseline" {
        "patch"
    } else {
        "none"
    }
}

fn is_marked(comment: &str) -> bool {
    comment.starts_with(COMMENT_PREFIX)
}

/// Patch counts from the plugin output of `AWS-RunPatchBaseline`, when it prints them. The
/// parser reads `Name: number` and `Name = number` lines and nothing else. Returns `None` when
/// no count is found. The layout is not a documented contract, so a miss shows the raw output.
pub fn parse_patch_summary(stdout: &str) -> Option<PatchSummary> {
    let mut s = PatchSummary {
        installed: None,
        missing: None,
        failed: None,
        reboot: None,
    };
    let mut found = false;
    for line in stdout.lines() {
        let l = line.trim().trim_matches(|c| c == '"' || c == ',');
        let lower = l.to_ascii_lowercase();
        let Some((key, value)) = lower.split_once([':', '=']) else {
            continue;
        };
        let key: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let value = value.trim().trim_matches(|c| c == '"' || c == ',');
        let number = value.parse::<u32>().ok();
        match key.as_str() {
            "installednumber" | "installedcount" | "installed" => {
                s.installed = number.or(s.installed);
                found |= number.is_some();
            }
            "missingnumber" | "missingcount" | "missing" => {
                s.missing = number.or(s.missing);
                found |= number.is_some();
            }
            "failednumber" | "failedcount" | "failed" => {
                s.failed = number.or(s.failed);
                found |= number.is_some();
            }
            "rebootoption" | "rebootrequired" | "reboot" => {
                let yes = value.contains("true")
                    || value.contains("yes")
                    || value.contains("rebootifneeded")
                    || value.contains("required");
                let no = value.contains("false") || value.contains("no");
                if yes || no {
                    s.reboot = Some(yes && !no);
                    found = true;
                }
            }
            _ => {}
        }
    }
    found.then_some(s)
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> RemoteExecService<A, C, S, K> {
    fn history_row(&self, c: &CommandInfo) -> HistoryRow {
        let run = {
            let st = self.lock();
            st.runs
                .iter()
                .find(|r| r.command_id.as_deref() == Some(c.command_id.as_str()))
                .map(|r| (r.plan_id.as_str().to_owned(), r.preset.is_some()))
        };
        let preset = match &run {
            Some((_, true)) => "connectivity",
            _ => preset_of(&c.document_name),
        };
        HistoryRow {
            command_id: c.command_id.clone(),
            document_name: redact_name(&c.document_name),
            preset: preset.to_owned(),
            status: redact_name(&c.status),
            status_details: redact_name(&c.status_details),
            requested_at: rfc3339(c.requested_at),
            target_count: c.target_count,
            completed_count: c.completed_count,
            error_count: c.error_count,
            delivery_timed_out_count: c.delivery_timed_out_count,
            comment: redact(&c.comment),
            origin: if is_marked(&c.comment) {
                "spiceconex"
            } else {
                "other"
            }
            .to_owned(),
            run_id: run.map(|(id, _)| id),
        }
    }

    /// One page of `ListCommands`, newest first (the order AWS returns).
    pub async fn list_command_history(&self, f: &HistoryFilter) -> Result<HistoryPage, AppError> {
        if let Some(d) = &f.document {
            validate_document_name(d)?;
        }
        if let Some(s) = &f.status {
            if !HISTORY_STATUSES.contains(&s.as_str()) {
                return Err(AppError::validation("Unknown command status"));
            }
        }
        if let (Some(a), Some(b)) = (f.from, f.to) {
            if a > b {
                return Err(AppError::validation("The start date is after the end date"));
            }
        }
        if let Some(t) = &f.next_token {
            validate_page_token(t)?;
        }
        self.sync().await.ok_or_else(no_context)?;
        let session = self.ctx.session().await?;
        let started = std::time::Instant::now();
        let page = self
            .aws
            .list_commands(
                &session.scope(),
                &ListCommandsRequest {
                    document_name: f.document.clone(),
                    status: f.status.clone(),
                    invoked_after: f.from,
                    invoked_before: f.to,
                    next_token: f.next_token.clone(),
                    ..ListCommandsRequest::default()
                },
            )
            .await?;
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        let total = page.items.len();
        let items: Vec<HistoryRow> = page
            .items
            .iter()
            .filter(|c| !f.spiceconex_only || is_marked(&c.comment))
            .map(|c| self.history_row(c))
            .collect();
        crate::applog::info(
            "commands",
            &format!(
                "history page: calls=1 rows={} shown={} more={} ms={}",
                total,
                items.len(),
                page.next_token.is_some(),
                started.elapsed().as_millis()
            ),
        );
        Ok(HistoryPage {
            hidden: u32::try_from(total - items.len()).unwrap_or(0),
            items,
            next_token: page.next_token,
        })
    }

    /// One command and its nodes: `ListCommands` by ID, then `ListCommandInvocations` pages.
    pub async fn get_command_history(&self, command_id: &str) -> Result<HistoryDetail, AppError> {
        validate_command_id(command_id)?;
        self.sync().await.ok_or_else(no_context)?;
        let session = self.ctx.session().await?;
        let started = std::time::Instant::now();
        let one = self
            .aws
            .list_commands(
                &session.scope(),
                &ListCommandsRequest {
                    command_id: Some(command_id.to_owned()),
                    ..ListCommandsRequest::default()
                },
            )
            .await?;
        let info = one
            .items
            .into_iter()
            .find(|c| c.command_id == command_id)
            .ok_or_else(|| {
                AppError::not_found("The command was not found in this account and Region")
            })?;
        let mut nodes = Vec::new();
        let mut token: Option<String> = None;
        let mut calls = 1;
        let mut truncated = false;
        for page_no in 0..POLL_MAX_INVOCATION_PAGES {
            let page = self
                .aws
                .list_command_invocations(&session.scope(), command_id, token.as_deref())
                .await?;
            calls += 1;
            nodes.extend(page.items.into_iter().map(|i| HistoryNode {
                state: classify_invocation(&i.status, &i.status_details),
                node_id: i.instance_id,
                status: redact_name(&i.status),
                status_details: redact_name(&i.status_details),
            }));
            token = page.next_token;
            if token.is_none() {
                break;
            }
            truncated = page_no + 1 == POLL_MAX_INVOCATION_PAGES;
        }
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        crate::applog::info(
            "commands",
            &format!(
                "history detail: calls={calls} nodes={} ms={}",
                nodes.len(),
                started.elapsed().as_millis()
            ),
        );
        let parameters = info
            .parameters
            .iter()
            .map(|(k, v)| (redact_name(k), param_value(&v.join("\n"))))
            .collect();
        Ok(HistoryDetail {
            row: self.history_row(&info),
            parameters,
            nodes,
            nodes_truncated: truncated,
        })
    }

    /// Output of one node of a past command. One `GetCommandInvocation` call.
    pub async fn get_command_history_output(
        &self,
        command_id: &str,
        node_id: &str,
    ) -> Result<HistoryOutput, AppError> {
        validate_command_id(command_id)?;
        crate::domain::validate::validate_node_id(node_id)?;
        self.sync().await.ok_or_else(no_context)?;
        let session = self.ctx.session().await?;
        let out = self
            .aws
            .get_command_invocation(&session.scope(), command_id, node_id)
            .await?;
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        let stdout = strip_display_controls(&out.stdout);
        let stderr = strip_display_controls(&out.stderr);
        Ok(HistoryOutput {
            node_id: node_id.to_owned(),
            status: redact_name(&out.status),
            status_details: redact_name(&out.status_details),
            response_code: out.response_code,
            stdout_truncated: out.stdout.chars().count() >= STDOUT_LIMIT,
            stderr_truncated: out.stderr.chars().count() >= STDERR_LIMIT,
            patch: parse_patch_summary(&stdout),
            stdout: redact(&stdout),
            stderr: redact(&stderr),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_counts_and_reboot() {
        let s = parse_patch_summary(
            "Operation: Install\nInstalledCount: 12\nMissing Number: 3\nFailed = 1\nRebootOption: RebootIfNeeded\n",
        )
        .unwrap();
        assert_eq!(s.installed, Some(12));
        assert_eq!(s.missing, Some(3));
        assert_eq!(s.failed, Some(1));
        assert_eq!(s.reboot, Some(true));
    }

    #[test]
    fn no_counts_gives_none() {
        assert!(parse_patch_summary("nginx.service: active (running)\n").is_none());
        assert!(parse_patch_summary("").is_none());
    }

    #[test]
    fn marker_decides_origin() {
        assert!(is_marked("spiceconex:ab12cd34"));
        assert!(!is_marked("nightly patching"));
    }
}
