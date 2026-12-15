//! Display and request structs of the Automation screen (M20, ADR-0018). Built from the core
//! display models, never from a plan's request or a credential. Text that came from AWS is
//! redacted again here. Parameter values on the review are the user's own input and are shown in
//! full (the review exists for that); the backend never writes them down.
use serde::{Deserialize, Serialize};
use spice_core::domain::automation::{
    AutomationPlanView, DocListView, DocView, ExecutionListView, ExecutionView, StepView,
};
use spice_core::redact::redact;
use spice_core::services::automation::StartResult;
use ts_rs::TS;

fn small(n: i64) -> u32 {
    u32::try_from(n.max(0)).unwrap_or(u32::MAX)
}

fn ron(s: &Option<String>) -> Option<String> {
    s.as_deref().map(spice_core::redact::redact_name)
}
fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NameValueDto {
    pub name: String,
    pub value: String,
}

fn pairs(v: &[(String, String)]) -> Vec<NameValueDto> {
    v.iter()
        .map(|(n, x)| NameValueDto {
            name: spice_core::redact::redact_name(n),
            value: redact(x),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationDocSummaryDto {
    pub name: String,
    /// The name to use in later calls: an ARN for a document shared by another account.
    pub api_name: String,
    pub owner: String,
    pub version: String,
    pub platform_types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationDocListDto {
    pub items: Vec<AutomationDocSummaryDto>,
    pub next_token: Option<String>,
}

impl From<&DocListView> for AutomationDocListDto {
    fn from(v: &DocListView) -> Self {
        Self {
            items: v
                .items
                .iter()
                .map(|d| AutomationDocSummaryDto {
                    name: spice_core::redact::redact_name(&d.name),
                    api_name: d.api_name.clone(),
                    owner: spice_core::redact::redact_name(&d.owner),
                    version: spice_core::redact::redact_name(&d.version),
                    platform_types: d
                        .platform_types
                        .iter()
                        .map(|p| spice_core::redact::redact_name(p))
                        .collect(),
                })
                .collect(),
            next_token: v.next_token.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationParamSpecDto {
    pub name: String,
    pub declared_type: String,
    /// `string`, `string_list`, `boolean`, `integer`, `map_list`, `string_map`, `instance_id`
    /// or `instance_id_list`.
    pub kind: String,
    pub description: String,
    pub default: Option<String>,
    pub allowed_values: Vec<String>,
    pub allowed_pattern: Option<String>,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationDocDto {
    pub name: String,
    pub owner: String,
    pub version: String,
    pub status: String,
    pub description: String,
    pub schema_version: String,
    pub platform_types: Vec<String>,
    pub parameters: Vec<AutomationParamSpecDto>,
    pub schema_limited: bool,
    pub assume_role_declared: bool,
}

impl From<&DocView> for AutomationDocDto {
    fn from(d: &DocView) -> Self {
        Self {
            name: spice_core::redact::redact_name(&d.name),
            owner: spice_core::redact::redact_name(&d.owner),
            version: spice_core::redact::redact_name(&d.version),
            status: spice_core::redact::redact_name(&d.status),
            description: spice_core::redact::redact_name(&d.description),
            schema_version: spice_core::redact::redact_name(&d.schema_version),
            platform_types: d
                .platform_types
                .iter()
                .map(|p| spice_core::redact::redact_name(p))
                .collect(),
            parameters: d
                .parameters
                .iter()
                .map(|p| AutomationParamSpecDto {
                    name: spice_core::redact::redact_name(&p.name),
                    declared_type: spice_core::redact::redact_name(&p.declared_type),
                    kind: p.kind.clone(),
                    description: spice_core::redact::redact_name(&p.description),
                    default: ro(&p.default),
                    allowed_values: p
                        .allowed_values
                        .iter()
                        .map(|v| spice_core::redact::redact_name(v))
                        .collect(),
                    allowed_pattern: ro(&p.allowed_pattern),
                    required: p.required,
                })
                .collect(),
            schema_limited: d.schema_limited,
            assume_role_declared: d.assume_role_declared,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct AutomationParamInput {
    pub name: String,
    /// Text as typed. A list is one item per line, MapList and StringMap are JSON text. Blank
    /// means "use the document default".
    pub value: String,
}

/// What the plan form sends. `version` is `$DEFAULT`, `$LATEST` or a number.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct AutomationPlanRequest {
    pub document: String,
    pub version: String,
    pub parameters: Vec<AutomationParamInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationParamDto {
    pub name: String,
    pub values: Vec<String>,
    pub from_default: bool,
    pub redacted: bool,
}

/// The review model of a stored plan. Every field the review screen shows is here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationPlanDto {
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
    pub description: String,
    pub mode: String,
    pub parameters: Vec<AutomationParamDto>,
    pub assume_role_declared: bool,
    pub assume_role: Option<String>,
    pub client_token: String,
    pub effect_text: String,
    pub cancel_text: String,
    pub cloudtrail_note: String,
    pub expires_in_seconds: u32,
}

impl From<&AutomationPlanView> for AutomationPlanDto {
    fn from(p: &AutomationPlanView) -> Self {
        Self {
            plan_id: p.plan_id.clone(),
            account_id: p.account_id.clone(),
            region: p.region.clone(),
            principal_arn: spice_core::redact::redact_name(&p.principal_arn),
            production: p.production,
            matched_pattern: ro(&p.matched_pattern),
            document_name: p.document_name.clone(),
            document_owner: spice_core::redact::redact_name(&p.document_owner),
            document_version: spice_core::redact::redact_name(&p.document_version),
            // 64 hex characters read as a secret shape by the redactor; shown as AWS produced it.
            document_hash: p.document_hash.clone(),
            document_hash_type: spice_core::redact::redact_name(&p.document_hash_type),
            description: spice_core::redact::redact_name(&p.description),
            mode: p.mode.clone(),
            parameters: p
                .parameters
                .iter()
                .map(|q| AutomationParamDto {
                    name: q.name.clone(),
                    values: q.values.clone(),
                    from_default: q.from_default,
                    redacted: q.redacted,
                })
                .collect(),
            assume_role_declared: p.assume_role_declared,
            assume_role: ro(&p.assume_role),
            client_token: p.client_token.clone(),
            effect_text: p.effect_text.clone(),
            cancel_text: p.cancel_text.clone(),
            cloudtrail_note: p.cloudtrail_note.clone(),
            expires_in_seconds: small(p.expires_in_seconds),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationStartDto {
    pub execution_id: Option<String>,
    pub outcome_unknown: bool,
    pub retried: bool,
    pub notice: Option<String>,
}

impl From<&StartResult> for AutomationStartDto {
    fn from(s: &StartResult) -> Self {
        Self {
            execution_id: ron(&s.execution_id),
            outcome_unknown: s.outcome_unknown,
            retried: s.retried,
            notice: ro(&s.notice),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationStepDto {
    pub name: String,
    pub action: String,
    /// AWS status, verbatim.
    pub status: String,
    /// `ok`, `running`, `failed`, `cancelled` or `unknown`.
    pub chip: String,
    pub terminal: bool,
    pub start: Option<String>,
    pub end: Option<String>,
    pub failure_message: Option<String>,
    pub outputs: Vec<NameValueDto>,
}

fn step_dto(s: &StepView) -> AutomationStepDto {
    AutomationStepDto {
        name: spice_core::redact::redact_name(&s.name),
        action: spice_core::redact::redact_name(&s.action),
        status: spice_core::redact::redact_name(&s.status),
        chip: s.chip.clone(),
        terminal: s.terminal,
        start: ro(&s.start),
        end: ro(&s.end),
        failure_message: ro(&s.failure_message),
        outputs: pairs(&s.outputs),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationExecutionDto {
    pub execution_id: String,
    pub parent_execution_id: Option<String>,
    pub document_name: String,
    pub document_version: String,
    /// AWS status, verbatim. Empty before the first read.
    pub status: String,
    pub chip: String,
    pub terminal: bool,
    pub failure_message: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub executed_by: Option<String>,
    pub current_step: Option<String>,
    pub current_action: Option<String>,
    pub outputs: Vec<NameValueDto>,
    pub steps: Vec<AutomationStepDto>,
    pub steps_error: Option<String>,
    pub cancel_requested: bool,
    pub started_here: bool,
    pub calls: u32,
    pub next_poll_seconds: u32,
    pub denied_action: Option<crate::dto::DeniedActionDto>,
    pub notice: Option<String>,
    pub cancel_text: String,
}

impl From<&ExecutionView> for AutomationExecutionDto {
    fn from(e: &ExecutionView) -> Self {
        Self {
            execution_id: spice_core::redact::redact_name(&e.execution_id),
            parent_execution_id: ron(&e.parent_execution_id),
            document_name: spice_core::redact::redact_name(&e.document_name),
            document_version: spice_core::redact::redact_name(&e.document_version),
            status: spice_core::redact::redact_name(&e.status),
            chip: e.chip.clone(),
            terminal: e.terminal,
            failure_message: ro(&e.failure_message),
            start: ro(&e.start),
            end: ro(&e.end),
            executed_by: ron(&e.executed_by),
            current_step: ron(&e.current_step),
            current_action: ron(&e.current_action),
            outputs: pairs(&e.outputs),
            steps: e.steps.iter().map(step_dto).collect(),
            steps_error: ro(&e.steps_error),
            cancel_requested: e.cancel_requested,
            started_here: e.started_here,
            calls: e.calls,
            next_poll_seconds: small(e.next_poll_seconds),
            denied_action: e
                .denied_action
                .as_ref()
                .map(|d| crate::dto::DeniedActionDto {
                    action: spice_core::redact::redact_name(&d.action),
                    resource: d.resource.as_deref().map(redact),
                }),
            notice: ro(&e.notice),
            cancel_text: e.cancel_text.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AutomationExecutionListDto {
    pub items: Vec<AutomationExecutionDto>,
    pub next_token: Option<String>,
}

impl From<&ExecutionListView> for AutomationExecutionListDto {
    fn from(v: &ExecutionListView) -> Self {
        Self {
            items: v.items.iter().map(AutomationExecutionDto::from).collect(),
            next_token: v.next_token.clone(),
        }
    }
}

/// Filters of the recent-executions list. `status` wins over `problems_only`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct AutomationListRequest {
    pub status: Option<String>,
    pub document_prefix: Option<String>,
    pub problems_only: bool,
    pub next_token: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use spice_core::domain::automation::DocSummaryView;

    #[test]
    fn long_document_names_are_listed_not_redacted() {
        let long = "AWSSupport-Troubleshoot-ManagedInstance-ConnectivityCheck-v2-extra-long";
        assert!(long.len() >= 40);
        let v = DocListView {
            items: vec![DocSummaryView {
                name: long.to_owned(),
                api_name: long.to_owned(),
                owner: "Amazon".to_owned(),
                version: "1".to_owned(),
                platform_types: vec!["Linux".to_owned()],
            }],
            next_token: None,
        };
        let dto = AutomationDocListDto::from(&v);
        assert_eq!(dto.items[0].name, long);
        assert_eq!(dto.items[0].api_name, long);
    }
}
