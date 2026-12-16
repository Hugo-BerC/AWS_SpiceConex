//! Automation calls (M20, ADR-0018). `StartAutomationExecution` and `StopAutomationExecution` use
//! the one-attempt client: the service decides about the single idempotent repeat of a start.
//! The reads use the standard 3-attempt client. Parameter values are never logged.
use crate::errors::map_run_error;
use crate::sdk::SdkAws;
use aws_sdk_ssm::types::{
    AutomationExecutionFilter, AutomationExecutionFilterKey, DocumentFormat,
    DocumentKeyValuesFilter, ExecutionMode, StopType,
};
use aws_smithy_types::error::metadata::ProvideErrorMetadata;
use aws_smithy_types::DateTime;
use core::domain::automation::{
    is_numeric_version, validate_document_name, validate_execution_id, validate_version_choice,
    DocOwner, ParamSpec,
};
use core::error::{AppError, ErrorKind};
use core::ports::{
    AutomationDocSummary, AutomationDocsPage, AutomationDocument, AutomationExecution,
    AutomationExecutionsPage, AutomationStep, AutomationStepsPage, ListAutomationExecutionsRequest,
    Scope, StartAutomationRequest,
};
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt::Debug;
use time::OffsetDateTime;

/// IAM actions of the Automation module, for documentation only.
pub const AUTOMATION_ACTIONS: &[&str] = &[
    "ssm:ListDocuments",
    "ssm:DescribeDocument",
    "ssm:GetDocument",
    "ssm:StartAutomationExecution",
    "ssm:GetAutomationExecution",
    "ssm:DescribeAutomationStepExecutions",
    "ssm:DescribeAutomationExecutions",
    "ssm:StopAutomationExecution",
];

const DOC_PAGE: i32 = 50;
const EXEC_PAGE: i32 = 50;
const STEP_PAGE: i32 = 50;
const MAX_PARAMETERS: usize = 50;

fn text(v: Option<&str>) -> String {
    v.unwrap_or_default().to_owned()
}

fn when(t: Option<&DateTime>) -> Option<OffsetDateTime> {
    t.and_then(|t| OffsetDateTime::from_unix_timestamp(t.secs()).ok())
}

fn map_of(m: Option<&HashMap<String, Vec<String>>>) -> BTreeMap<String, Vec<String>> {
    m.map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

fn unexpected(detail: &str) -> AppError {
    AppError::new(
        ErrorKind::Internal,
        "Unexpected response from AWS",
        detail,
        false,
    )
}

/// Automation error codes that need their own text. Everything else goes through `map_run_error`.
fn map_automation_error<E, R>(
    action: &str,
    err: &aws_smithy_runtime_api::client::result::SdkError<E, R>,
) -> AppError
where
    E: Error + ProvideErrorMetadata + Send + Sync + 'static,
    R: Debug,
{
    let msg = |kind, text: &str| {
        let detail = aws_smithy_types::error::display::DisplayErrorContext(err).to_string();
        AppError::new(kind, text, &detail, true)
    };
    match ProvideErrorMetadata::code(err) {
        Some("AutomationDefinitionNotFoundException") => msg(
            ErrorKind::NotFound,
            "The runbook was not found in this account and Region",
        ),
        Some("AutomationDefinitionVersionNotFoundException") => msg(
            ErrorKind::Validation,
            "The runbook version no longer exists",
        ),
        Some("InvalidAutomationExecutionParametersException") => msg(
            ErrorKind::Validation,
            "AWS refused the parameters for this runbook",
        ),
        Some("AutomationExecutionLimitExceededException") => msg(
            ErrorKind::Throttled,
            "Too many Automation executions are running in this account. Try again later.",
        ),
        Some("IdempotentParameterMismatch") => msg(
            ErrorKind::Validation,
            "AWS already has an execution for this plan with other parameters",
        ),
        Some("AutomationExecutionNotFoundException") => msg(
            ErrorKind::NotFound,
            "The execution was not found in this account and Region",
        ),
        Some("InvalidAutomationStatusUpdateException") => msg(
            ErrorKind::Validation,
            "The execution cannot be cancelled in its current state",
        ),
        Some("InvalidFilterValue") | Some("InvalidFilterKey") if action == "ssm:ListDocuments" => {
            msg(
                ErrorKind::Validation,
                "AWS refused the document filter. Pick another owner and try again.",
            )
        }
        Some("InvalidNextToken") if action == "ssm:ListDocuments" => msg(
            ErrorKind::Validation,
            "The list page expired. Search again from the start.",
        ),
        Some("InvalidDocumentType") => msg(
            ErrorKind::Unsupported,
            "The document is not an Automation runbook",
        ),
        _ => map_run_error(action, err),
    }
}

fn summary(d: &aws_sdk_ssm::types::DocumentIdentifier) -> Option<AutomationDocSummary> {
    Some(AutomationDocSummary {
        name: d.name()?.to_owned(),
        owner: text(d.owner()),
        document_version: text(d.document_version()),
        platform_types: d
            .platform_types()
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect(),
    })
}

fn execution(e: &aws_sdk_ssm::types::AutomationExecution) -> AutomationExecution {
    AutomationExecution {
        execution_id: text(e.automation_execution_id()),
        document_name: text(e.document_name()),
        document_version: text(e.document_version()),
        status: text(e.automation_execution_status().map(|s| s.as_str())),
        failure_message: e.failure_message().map(str::to_owned),
        start: when(e.execution_start_time()),
        end: when(e.execution_end_time()),
        executed_by: e.executed_by().map(str::to_owned),
        parent_execution_id: e.parent_automation_execution_id().map(str::to_owned),
        current_step: e.current_step_name().map(str::to_owned),
        current_action: e.current_action().map(str::to_owned),
        outputs: map_of(e.outputs()),
    }
}

fn metadata(e: &aws_sdk_ssm::types::AutomationExecutionMetadata) -> AutomationExecution {
    AutomationExecution {
        execution_id: text(e.automation_execution_id()),
        document_name: text(e.document_name()),
        document_version: text(e.document_version()),
        status: text(e.automation_execution_status().map(|s| s.as_str())),
        failure_message: e.failure_message().map(str::to_owned),
        start: when(e.execution_start_time()),
        end: when(e.execution_end_time()),
        executed_by: e.executed_by().map(str::to_owned),
        parent_execution_id: e.parent_automation_execution_id().map(str::to_owned),
        current_step: e.current_step_name().map(str::to_owned),
        current_action: e.current_action().map(str::to_owned),
        outputs: map_of(e.outputs()),
    }
}

fn step(s: &aws_sdk_ssm::types::StepExecution) -> AutomationStep {
    AutomationStep {
        name: text(s.step_name()),
        action: text(s.action()),
        status: text(s.step_status().map(|x| x.as_str())),
        start: when(s.execution_start_time()),
        end: when(s.execution_end_time()),
        failure_message: s.failure_message().map(str::to_owned),
        outputs: map_of(s.outputs()),
    }
}

fn exec_filter(
    key: AutomationExecutionFilterKey,
    values: Vec<String>,
) -> Result<AutomationExecutionFilter, AppError> {
    AutomationExecutionFilter::builder()
        .key(key)
        .set_values(Some(values))
        .build()
        .map_err(|_| AppError::internal("Unexpected request error"))
}

impl SdkAws {
    pub(crate) async fn do_list_automation_documents(
        &self,
        scope: &Scope<'_>,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        self.do_list_documents(scope, "Automation", owner, next_token)
            .await
    }
    /// One page of `ListDocuments` for a `DocumentType` (`Automation` or `Command`).
    pub(crate) async fn do_list_documents(
        &self,
        scope: &Scope<'_>,
        doc_type: &str,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        let client = aws_sdk_ssm::Client::new(&self.sdk_config_throttle_aware(scope));
        let started = std::time::Instant::now();
        let mut req = client
            .list_documents()
            .filters(
                DocumentKeyValuesFilter::builder()
                    .key("DocumentType")
                    .values(doc_type)
                    .build(),
            )
            .max_results(DOC_PAGE)
            .set_next_token(next_token.map(str::to_owned));
        if let Some(v) = owner.filter_value() {
            req = req.filters(
                DocumentKeyValuesFilter::builder()
                    .key("Owner")
                    .values(v)
                    .build(),
            );
        }
        core::applog::debug(
            "automation",
            &format!(
                "ListDocuments filters: DocumentType={doc_type}, Owner={}, page={}",
                owner.filter_value().unwrap_or("(none)"),
                if next_token.is_some() {
                    "next"
                } else {
                    "first"
                }
            ),
        );
        let out = req.send().await.map_err(|e| {
            core::applog::warn(
                "automation",
                &format!(
                    "ListDocuments failed: Owner={} code={}",
                    owner.filter_value().unwrap_or("(none)"),
                    ProvideErrorMetadata::code(&e).unwrap_or("none")
                ),
            );
            map_automation_error("ssm:ListDocuments", &e)
        })?;
        core::applog::debug(
            "automation",
            &format!(
                "ListDocuments ok: items={} more={} ms={}",
                out.document_identifiers().len(),
                out.next_token().is_some(),
                started.elapsed().as_millis()
            ),
        );
        Ok(AutomationDocsPage {
            items: out
                .document_identifiers()
                .iter()
                .filter_map(summary)
                .collect(),
            next_token: out.next_token().map(str::to_owned),
        })
    }

    pub(crate) async fn do_describe_automation_document(
        &self,
        scope: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> Result<AutomationDocument, AppError> {
        self.do_describe_document_schema(scope, name, version).await
    }
    /// `DescribeDocument` and `GetDocument` of an Automation or a Command document.
    pub(crate) async fn do_describe_document_schema(
        &self,
        scope: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> Result<AutomationDocument, AppError> {
        validate_document_name(name)?;
        validate_version_choice(version)?;
        let client = aws_sdk_ssm::Client::new(&self.sdk_config_throttle_aware(scope));
        let out = client
            .describe_document()
            .name(name)
            .document_version(version)
            .send()
            .await
            .map_err(|e| map_automation_error("ssm:DescribeDocument", &e))?;
        let d = out
            .document()
            .ok_or_else(|| unexpected("DescribeDocument response had no Document"))?;
        let resolved = text(d.document_version());
        let described_params = d
            .parameters()
            .iter()
            .take(MAX_PARAMETERS)
            .filter_map(|p| {
                Some(ParamSpec::basic(
                    p.name()?,
                    p.r#type().map_or("String", |t| t.as_str()),
                    p.description().unwrap_or_default(),
                    p.default_value(),
                ))
            })
            .collect();
        // The content gives allowed values and patterns. It is optional: a denied GetDocument
        // leaves the form to the types DescribeDocument lists, and AWS validates the rest.
        let content = if is_numeric_version(&resolved) {
            client
                .get_document()
                .name(name)
                .document_version(&resolved)
                .document_format(DocumentFormat::Json)
                .send()
                .await
                .ok()
                .and_then(|g| g.content().map(str::to_owned))
        } else {
            None
        };
        Ok(AutomationDocument {
            name: text(d.name()),
            version: resolved,
            hash: text(d.hash()),
            hash_type: text(d.hash_type().map(|h| h.as_str())),
            document_type: text(d.document_type().map(|t| t.as_str())),
            owner: text(d.owner()),
            status: text(d.status().map(|s| s.as_str())),
            description: text(d.description()),
            platform_types: d
                .platform_types()
                .iter()
                .map(|p| p.as_str().to_owned())
                .collect(),
            described_params,
            content,
        })
    }

    pub(crate) async fn do_start_automation_execution(
        &self,
        scope: &Scope<'_>,
        r: &StartAutomationRequest,
    ) -> Result<String, AppError> {
        validate_document_name(&r.document_name)?;
        // Never `$LATEST` or `$DEFAULT`: the previewed version is the executed one.
        if !is_numeric_version(&r.document_version) {
            return Err(AppError::validation(
                "The document version must be a number",
            ));
        }
        validate_execution_id(&r.client_token)
            .map_err(|_| AppError::validation("Invalid client token"))?;
        if r.parameters.len() > MAX_PARAMETERS {
            return Err(AppError::validation("Too many parameters"));
        }
        let parameters: HashMap<String, Vec<String>> = r
            .parameters
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        // One attempt, no retry at any layer. Mode Auto; no targets, maps, locations or tags.
        let client = aws_sdk_ssm::Client::new(&self.sdk_config_with_attempts(scope, 1));
        let out = client
            .start_automation_execution()
            .document_name(&r.document_name)
            .document_version(&r.document_version)
            .set_parameters((!parameters.is_empty()).then_some(parameters))
            .client_token(&r.client_token)
            .mode(ExecutionMode::Auto)
            .send()
            .await
            .map_err(|e| map_automation_error("ssm:StartAutomationExecution", &e))?;
        out.automation_execution_id()
            .map(str::to_owned)
            .ok_or_else(|| unexpected("StartAutomationExecution response had no execution ID"))
    }

    pub(crate) async fn do_get_automation_execution(
        &self,
        scope: &Scope<'_>,
        execution_id: &str,
    ) -> Result<AutomationExecution, AppError> {
        validate_execution_id(execution_id)?;
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .get_automation_execution()
            .automation_execution_id(execution_id)
            .send()
            .await
            .map_err(|e| map_automation_error("ssm:GetAutomationExecution", &e))?;
        out.automation_execution()
            .map(execution)
            .ok_or_else(|| unexpected("GetAutomationExecution response had no execution"))
    }

    pub(crate) async fn do_describe_automation_step_executions(
        &self,
        scope: &Scope<'_>,
        execution_id: &str,
        next_token: Option<&str>,
    ) -> Result<AutomationStepsPage, AppError> {
        validate_execution_id(execution_id)?;
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .describe_automation_step_executions()
            .automation_execution_id(execution_id)
            .max_results(STEP_PAGE)
            .set_next_token(next_token.map(str::to_owned))
            .send()
            .await
            .map_err(|e| map_automation_error("ssm:DescribeAutomationStepExecutions", &e))?;
        Ok(AutomationStepsPage {
            items: out.step_executions().iter().map(step).collect(),
            next_token: out.next_token().map(str::to_owned),
        })
    }

    pub(crate) async fn do_list_automation_executions(
        &self,
        scope: &Scope<'_>,
        r: &ListAutomationExecutionsRequest,
    ) -> Result<AutomationExecutionsPage, AppError> {
        let mut filters = Vec::new();
        if !r.statuses.is_empty() {
            filters.push(exec_filter(
                AutomationExecutionFilterKey::ExecutionStatus,
                r.statuses.clone(),
            )?);
        }
        if let Some(p) = &r.document_prefix {
            filters.push(exec_filter(
                AutomationExecutionFilterKey::DocumentNamePrefix,
                vec![p.clone()],
            )?);
        }
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .describe_automation_executions()
            .set_filters((!filters.is_empty()).then_some(filters))
            .max_results(EXEC_PAGE)
            .set_next_token(r.next_token.clone())
            .send()
            .await
            .map_err(|e| map_automation_error("ssm:DescribeAutomationExecutions", &e))?;
        Ok(AutomationExecutionsPage {
            items: out
                .automation_execution_metadata_list()
                .iter()
                .map(metadata)
                .collect(),
            next_token: out.next_token().map(str::to_owned),
        })
    }

    pub(crate) async fn do_stop_automation_execution(
        &self,
        scope: &Scope<'_>,
        execution_id: &str,
    ) -> Result<(), AppError> {
        validate_execution_id(execution_id)?;
        let client = aws_sdk_ssm::Client::new(&self.sdk_config_with_attempts(scope, 1));
        client
            .stop_automation_execution()
            .automation_execution_id(execution_id)
            .r#type(StopType::Cancel)
            .send()
            .await
            .map_err(|e| map_automation_error("ssm:StopAutomationExecution", &e))?;
        Ok(())
    }
}
