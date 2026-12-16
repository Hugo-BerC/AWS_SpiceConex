//! Run Command calls (docs/aws/m8-run-command.md). `SendCommand` and `CancelCommand` use the
//! one-attempt client and are never retried. The reads use the standard 3-attempt client.
use crate::errors::map_run_error;
use crate::sdk::SdkAws;
use aws_sdk_ssm::types::{CommandFilter, CommandFilterKey, DocumentHashType};
use aws_smithy_types::date_time::Format;
use aws_smithy_types::DateTime;
use core::domain::validate::{validate_node_id, validate_node_ids};
use core::error::AppError;
use core::ports::{
    CommandInfo, CommandsPage, DocumentInfo, InvocationInfo, InvocationOutput, InvocationsPage,
    ListCommandsRequest, Scope, SendCommandRequest,
};
use std::collections::HashMap;
use time::OffsetDateTime;

/// IAM actions the Run Command calls need. The policy test compares them with
/// `policies/run-command-least-privilege.json`.
pub const RUN_COMMAND_ACTIONS: &[&str] = &[
    "ssm:SendCommand",
    "ssm:DescribeDocument",
    "ssm:ListCommands",
    "ssm:ListCommandInvocations",
    "ssm:GetCommandInvocation",
    "ssm:CancelCommand",
];

const PAGE_SIZE: i32 = 50;
/// Values the `ListCommands` `Status` filter accepts.
const COMMAND_STATUSES: &[&str] = &[
    "Pending",
    "InProgress",
    "Success",
    "Cancelled",
    "Failed",
    "TimedOut",
    "Cancelling",
];
const MAX_INSTANCE_IDS: usize = 50;
const COMMAND_ID_LEN: usize = 36;
const MAX_COMMENT_LEN: usize = 100;
const MIN_TIMEOUT: u32 = 30;
const MAX_TIMEOUT: u32 = 2_592_000;
/// `$DEFAULT` is resolved by the service to a numeric version once, at plan time.
const PLAN_VERSION: &str = "$DEFAULT";

fn invalid(text: &str) -> AppError {
    AppError::validation(text)
}

fn valid_document_name(name: &str) -> bool {
    (3..=256).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '/'))
}

fn is_numeric_version(v: &str) -> bool {
    !v.is_empty() && v.len() <= 10 && !v.starts_with('0') && v.chars().all(|c| c.is_ascii_digit())
}

fn valid_command_id(id: &str) -> bool {
    id.len() == COMMAND_ID_LEN && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn check_command_id(id: &str) -> Result<(), AppError> {
    if valid_command_id(id) {
        Ok(())
    } else {
        Err(invalid("Unknown command ID"))
    }
}

/// `^([1-9][0-9]*|[1-9][0-9]%|[1-9]%|100%)$` for concurrency, plus `0` for errors.
fn valid_limit(v: &str, allow_zero: bool) -> bool {
    if v.is_empty() || v.len() > 7 {
        return false;
    }
    if allow_zero && v == "0" {
        return true;
    }
    if let Some(p) = v.strip_suffix('%') {
        let ok_digits = !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit());
        let n: u32 = p.parse().unwrap_or(0);
        return ok_digits && !p.starts_with('0') && n <= 100 && (n >= 1 || allow_zero);
    }
    v.chars().all(|c| c.is_ascii_digit()) && !v.starts_with('0')
}

fn text(v: Option<&str>) -> String {
    v.unwrap_or_default().to_owned()
}

fn count(n: Option<i32>) -> u32 {
    u32::try_from(n.unwrap_or(0)).unwrap_or(0)
}

fn command_info(c: &aws_sdk_ssm::types::Command) -> CommandInfo {
    CommandInfo {
        command_id: text(c.command_id()),
        status: text(c.status().map(|s| s.as_str())),
        status_details: text(c.status_details()),
        comment: text(c.comment()),
        target_count: count(Some(c.target_count())),
        completed_count: count(Some(c.completed_count())),
        error_count: count(Some(c.error_count())),
        delivery_timed_out_count: count(Some(c.delivery_timed_out_count())),
        document_name: text(c.document_name()),
        requested_at: c
            .requested_date_time()
            .and_then(|t| OffsetDateTime::from_unix_timestamp(t.secs()).ok()),
        parameters: c
            .parameters()
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default(),
    }
}

fn filter(key: CommandFilterKey, value: String) -> Result<CommandFilter, AppError> {
    CommandFilter::builder()
        .key(key)
        .value(value)
        .build()
        .map_err(|_| AppError::internal("Unexpected request error"))
}

impl SdkAws {
    pub(crate) async fn do_describe_document(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> Result<DocumentInfo, AppError> {
        if !valid_document_name(name) {
            return Err(invalid("Invalid document name"));
        }
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .describe_document()
            .name(name)
            .document_version(PLAN_VERSION)
            .send()
            .await
            .map_err(|e| map_run_error("ssm:DescribeDocument", &e))?;
        let d = out.document().ok_or_else(|| {
            AppError::new(
                core::error::ErrorKind::Internal,
                "Unexpected response from AWS",
                "DescribeDocument response had no Document",
                false,
            )
        })?;
        Ok(DocumentInfo {
            name: text(d.name()),
            version: text(d.document_version()),
            hash: text(d.hash()),
            hash_type: text(d.hash_type().map(|h| h.as_str())),
            document_type: text(d.document_type().map(|t| t.as_str())),
            owner: text(d.owner()),
            status: text(d.status().map(|s| s.as_str())),
            platform_types: d
                .platform_types()
                .iter()
                .map(|p| p.as_str().to_owned())
                .collect(),
            parameter_names: d
                .parameters()
                .iter()
                .filter_map(|p| p.name().map(str::to_owned))
                .collect(),
        })
    }

    pub(crate) async fn do_send_command(
        &self,
        scope: &Scope<'_>,
        r: &SendCommandRequest,
    ) -> Result<CommandInfo, AppError> {
        if !valid_document_name(&r.document_name) {
            return Err(invalid("Invalid document name"));
        }
        // Never `$LATEST` or `$DEFAULT`: the previewed document is the executed one.
        if !is_numeric_version(&r.document_version) {
            return Err(invalid("The document version must be a number"));
        }
        if r.instance_ids.is_empty() || r.instance_ids.len() > MAX_INSTANCE_IDS {
            return Err(invalid("A command needs 1 to 50 targets"));
        }
        validate_node_ids(&r.instance_ids)?;
        let mut sorted = r.instance_ids.clone();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != r.instance_ids.len() {
            return Err(invalid("A target was listed twice"));
        }
        if r.comment.is_empty() || r.comment.chars().count() > MAX_COMMENT_LEN {
            return Err(invalid("Invalid command comment"));
        }
        if !valid_limit(&r.max_concurrency, false) || !valid_limit(&r.max_errors, true) {
            return Err(invalid("Invalid concurrency or error limit"));
        }
        if !(MIN_TIMEOUT..=MAX_TIMEOUT).contains(&r.timeout_seconds) {
            return Err(invalid("Invalid delivery timeout"));
        }
        let timeout =
            i32::try_from(r.timeout_seconds).map_err(|_| invalid("Invalid delivery timeout"))?;
        let hash_type = match (&r.document_hash, r.document_hash_type.as_deref()) {
            (Some(_), Some("Sha256")) => Some(DocumentHashType::Sha256),
            (None, None) => None,
            _ => return Err(invalid("Invalid document hash")),
        };
        let parameters: HashMap<String, Vec<String>> = r
            .parameters
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        // One attempt, no retry at any layer: an ambiguous outcome reaches the caller as `Network`.
        let client = aws_sdk_ssm::Client::new(&self.sdk_config_with_attempts(scope, 1));
        let out = client
            .send_command()
            .document_name(&r.document_name)
            .document_version(&r.document_version)
            .set_document_hash(r.document_hash.clone())
            .set_document_hash_type(hash_type)
            .set_instance_ids(Some(r.instance_ids.clone()))
            .set_parameters((!parameters.is_empty()).then_some(parameters))
            .comment(&r.comment)
            .max_concurrency(&r.max_concurrency)
            .max_errors(&r.max_errors)
            .timeout_seconds(timeout)
            .send()
            .await
            .map_err(|e| map_run_error("ssm:SendCommand", &e))?;
        match out.command() {
            Some(c) if c.command_id().is_some_and(valid_command_id) => Ok(command_info(c)),
            _ => Err(AppError::new(
                core::error::ErrorKind::Internal,
                "Unexpected response from AWS",
                "SendCommand response had no valid CommandId",
                false,
            )),
        }
    }

    pub(crate) async fn do_list_commands(
        &self,
        scope: &Scope<'_>,
        r: &ListCommandsRequest,
    ) -> Result<CommandsPage, AppError> {
        if let Some(id) = &r.command_id {
            check_command_id(id)?;
        }
        let mut filters = Vec::new();
        if let Some(t) = r.invoked_after {
            let stamp = DateTime::from_secs(t.unix_timestamp())
                .fmt(Format::DateTime)
                .map_err(|_| invalid("Invalid time"))?;
            filters.push(filter(CommandFilterKey::InvokedAfter, stamp)?);
        }
        if let Some(t) = r.invoked_before {
            let stamp = DateTime::from_secs(t.unix_timestamp())
                .fmt(Format::DateTime)
                .map_err(|_| invalid("Invalid time"))?;
            filters.push(filter(CommandFilterKey::InvokedBefore, stamp)?);
        }
        if let Some(s) = &r.status {
            if !COMMAND_STATUSES.contains(&s.as_str()) {
                return Err(invalid("Invalid command status"));
            }
            filters.push(filter(CommandFilterKey::Status, s.clone())?);
        }
        if let Some(name) = &r.document_name {
            if !valid_document_name(name) {
                return Err(invalid("Invalid document name"));
            }
            filters.push(filter(CommandFilterKey::DocumentName, name.clone())?);
        }
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .list_commands()
            .set_command_id(r.command_id.clone())
            .set_filters((!filters.is_empty()).then_some(filters))
            .max_results(PAGE_SIZE)
            .set_next_token(r.next_token.clone())
            .send()
            .await
            .map_err(|e| map_run_error("ssm:ListCommands", &e))?;
        Ok(CommandsPage {
            items: out.commands().iter().map(command_info).collect(),
            next_token: out.next_token().map(str::to_owned),
        })
    }

    pub(crate) async fn do_list_command_invocations(
        &self,
        scope: &Scope<'_>,
        command_id: &str,
        page_token: Option<&str>,
    ) -> Result<InvocationsPage, AppError> {
        check_command_id(command_id)?;
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .list_command_invocations()
            .command_id(command_id)
            .details(false)
            .max_results(PAGE_SIZE)
            .set_next_token(page_token.map(str::to_owned))
            .send()
            .await
            .map_err(|e| map_run_error("ssm:ListCommandInvocations", &e))?;
        Ok(InvocationsPage {
            items: out
                .command_invocations()
                .iter()
                .filter_map(|i| {
                    Some(InvocationInfo {
                        instance_id: i.instance_id()?.to_owned(),
                        status: text(i.status().map(|s| s.as_str())),
                        status_details: text(i.status_details()),
                    })
                })
                .collect(),
            next_token: out.next_token().map(str::to_owned),
        })
    }

    pub(crate) async fn do_get_command_invocation(
        &self,
        scope: &Scope<'_>,
        command_id: &str,
        instance_id: &str,
    ) -> Result<InvocationOutput, AppError> {
        check_command_id(command_id)?;
        validate_node_id(instance_id)?;
        // `PluginName` is omitted: the two enabled documents have one step (contract s7.3).
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .get_command_invocation()
            .command_id(command_id)
            .instance_id(instance_id)
            .send()
            .await
            .map_err(|e| map_run_error("ssm:GetCommandInvocation", &e))?;
        Ok(InvocationOutput {
            status: text(out.status().map(|s| s.as_str())),
            status_details: text(out.status_details()),
            stdout: text(out.standard_output_content()),
            stderr: text(out.standard_error_content()),
            // -1 means "not started or not received": the service value is passed through.
            response_code: Some(out.response_code()),
        })
    }

    pub(crate) async fn do_cancel_command(
        &self,
        scope: &Scope<'_>,
        command_id: &str,
        instance_ids: Option<&[String]>,
    ) -> Result<(), AppError> {
        check_command_id(command_id)?;
        if let Some(ids) = instance_ids {
            if ids.is_empty() || ids.len() > MAX_INSTANCE_IDS {
                return Err(invalid("Cancel needs 1 to 50 targets"));
            }
            validate_node_ids(ids)?;
        }
        let client = aws_sdk_ssm::Client::new(&self.sdk_config_with_attempts(scope, 1));
        client
            .cancel_command()
            .command_id(command_id)
            .set_instance_ids(instance_ids.map(<[String]>::to_vec))
            .send()
            .await
            .map_err(|e| map_run_error("ssm:CancelCommand", &e))?;
        Ok(())
    }
}
