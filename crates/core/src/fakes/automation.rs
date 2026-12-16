//! Automation state of `FakeAws` (M20, ADR-0018): documents with a JSON schema, executions that
//! advance one frame per `get` call, idempotent starts by client token, error injection keyed by
//! IAM action name, and recorded start and stop requests. Demo data: two documents of the
//! account (one with `AutomationAssumeRole` and an instance ID, one with allowed values), one
//! Amazon document, one shared document, and four executions (success, failed with a failed
//! step, in progress that advances, and a child of the failed one).
use crate::domain::automation::{
    parse_document_content, DocOwner, DocumentSchema, ParamKind, ParamSpec,
};
use crate::error::AppError;
use crate::ports::{
    AutomationDocSummary, AutomationDocsPage, AutomationDocument, AutomationExecution,
    AutomationExecutionsPage, AutomationStep, AutomationStepsPage, ListAutomationExecutionsRequest,
    StartAutomationRequest,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use time::OffsetDateTime;

pub const DEMO_EXEC_SUCCESS: &str = "0aaaaaaa-0000-4000-8000-000000000001";
pub const DEMO_EXEC_FAILED: &str = "0aaaaaaa-0000-4000-8000-000000000002";
pub const DEMO_EXEC_RUNNING: &str = "0aaaaaaa-0000-4000-8000-000000000003";
pub const DEMO_EXEC_CHILD: &str = "0aaaaaaa-0000-4000-8000-000000000004";
pub const DEMO_DOC_RESTART: &str = "SpiceConex-Demo-RestartInstance";
pub const DEMO_DOC_PATCH: &str = "SpiceConex-Demo-PatchWindow";
const DEMO_SHARED_OWNER: &str = "210987654321";

#[derive(Debug, Clone)]
pub struct FakeDoc {
    pub name: String,
    pub owner: String,
    pub version: String,
    pub description: String,
    pub content: Value,
}

/// One scripted execution: the status and steps shown after each `get` call, the last frame repeats.
#[derive(Debug, Clone)]
pub struct FakeExecution {
    pub base: AutomationExecution,
    pub frames: Vec<(String, Vec<AutomationStep>)>,
    pub polls: usize,
    pub client_token: Option<String>,
}

impl FakeExecution {
    fn frame(&self) -> usize {
        self.polls
            .saturating_sub(1)
            .min(self.frames.len().saturating_sub(1))
    }

    fn current(&self) -> AutomationExecution {
        let mut e = self.base.clone();
        if let Some((status, steps)) = self.frames.get(self.frame()) {
            e.status.clone_from(status);
            e.current_step = steps
                .iter()
                .find(|s| s.status == "InProgress")
                .map(|s| s.name.clone());
        }
        e
    }
}

/// A Run Command document of the demo account (`DocumentType` Command).
#[derive(Debug, Clone)]
pub struct FakeCommandDoc {
    pub name: String,
    pub owner: String,
    pub platforms: Vec<String>,
    pub description: String,
    pub content: Value,
}
pub(super) struct AutomationState {
    pub docs: Vec<FakeDoc>,
    pub command_docs: Vec<FakeCommandDoc>,
    pub executions: Vec<FakeExecution>,
    pub errors: Vec<(String, AppError)>,
    /// Failures of the next starts, in order. The flag says the request took effect anyway.
    pub start_failures: Vec<(AppError, bool)>,
    pub started: Vec<StartAutomationRequest>,
    pub stopped: Vec<String>,
    pub page_size: usize,
    /// Every Nth `ListDocuments` call (Command or Automation) answers `Throttled`. 0 is never.
    pub throttle_every: usize,
    /// Calls to `list_docs` and `list_command_docs`.
    pub list_calls: std::cell::Cell<usize>,
    /// Calls to `describe_command` and `describe`.
    pub describe_calls: std::cell::Cell<usize>,
    counter: u32,
}
impl AutomationState {
    /// Counts one list call and says whether the fake throttles it.
    fn throttled(&self) -> Option<AppError> {
        let n = self.list_calls.get() + 1;
        self.list_calls.set(n);
        (self.throttle_every > 0 && n.is_multiple_of(self.throttle_every))
            .then(|| AppError::throttled("ThrottlingException"))
    }
}

impl Default for AutomationState {
    fn default() -> Self {
        Self {
            docs: Vec::new(),
            command_docs: Vec::new(),
            executions: Vec::new(),
            errors: Vec::new(),
            start_failures: Vec::new(),
            started: Vec::new(),
            stopped: Vec::new(),
            page_size: 50,
            throttle_every: 0,
            list_calls: std::cell::Cell::new(0),
            describe_calls: std::cell::Cell::new(0),
            counter: 0,
        }
    }
}

fn ts(n: i64) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp(1_800_000_000 + n).ok()
}

fn step(name: &str, action: &str, status: &str, n: i64) -> AutomationStep {
    let done = !matches!(status, "InProgress" | "Pending");
    AutomationStep {
        name: name.to_owned(),
        action: action.to_owned(),
        status: status.to_owned(),
        start: (status != "Pending").then(|| ts(n)).flatten(),
        end: done.then(|| ts(n + 20)).flatten(),
        failure_message: None,
        outputs: BTreeMap::new(),
    }
}

fn restart_doc() -> Value {
    json!({
        "schemaVersion": "0.3",
        "description": "Restart an instance and wait until it is running again.",
        "assumeRole": "{{ AutomationAssumeRole }}",
        "parameters": {
            "InstanceId": {"type": "AWS::EC2::Instance::Id", "description": "The instance to restart."},
            "AutomationAssumeRole": {
                "type": "String",
                "description": "The role the runbook assumes. Leave empty to use the permissions of the caller.",
                "default": "",
                "allowedPattern": "^$|^arn:aws:iam::[0-9]{12}:role/[A-Za-z0-9+=,.@_/-]+$"
            },
            "Force": {"type": "Boolean", "description": "Stop without waiting for the guest.", "default": false}
        },
        "mainSteps": []
    })
}

fn patch_doc() -> Value {
    json!({
        "schemaVersion": "0.3",
        "description": "Scan or install patches on tagged instances.",
        "parameters": {
            "Operation": {
                "type": "String",
                "description": "What to do.",
                "allowedValues": ["Scan", "Install"],
                "default": "Scan"
            },
            "RebootOption": {
                "type": "String",
                "description": "Reboot behaviour after install.",
                "allowedValues": ["RebootIfNeeded", "NoReboot"]
            },
            "TagFilters": {
                "type": "MapList",
                "description": "Tag filters as a JSON array of objects.",
                "default": "[]"
            },
            "Environments": {
                "type": "StringList",
                "description": "Environment names, one per line.",
                "minItems": 1,
                "maxItems": 5
            },
            "MaxWaitMinutes": {"type": "Integer", "description": "Longest wait.", "default": "30"}
        },
        "mainSteps": []
    })
}

pub(super) fn demo_automation() -> AutomationState {
    let doc = |name: &str, owner: &str, description: &str, content: Value| FakeDoc {
        name: name.to_owned(),
        owner: owner.to_owned(),
        version: "2".to_owned(),
        description: description.to_owned(),
        content,
    };
    let docs = vec![
        doc(
            DEMO_DOC_RESTART,
            "123456789012",
            "Restart an instance.",
            restart_doc(),
        ),
        doc(
            DEMO_DOC_PATCH,
            "123456789012",
            "Scan or install patches.",
            patch_doc(),
        ),
        doc(
            "AWS-RestartEC2Instance",
            "Amazon",
            "Restart an EC2 instance.",
            restart_doc(),
        ),
        doc(
            "AWS-PatchInstanceWithRollback",
            "Amazon",
            "Patch an instance and roll back on failure.",
            patch_doc(),
        ),
        doc(
            "AWS-PatchAsgInstance",
            "Amazon",
            "Patch an Auto Scaling group instance.",
            patch_doc(),
        ),
        doc(
            "Shared-Demo-Cleanup",
            DEMO_SHARED_OWNER,
            "Shared cleanup runbook.",
            patch_doc(),
        ),
    ];
    let exec = |id: &str, doc: &str, status: &str, n: i64| AutomationExecution {
        execution_id: id.to_owned(),
        document_name: doc.to_owned(),
        document_version: "2".to_owned(),
        status: status.to_owned(),
        start: ts(n),
        end: (status != "InProgress").then(|| ts(n + 90)).flatten(),
        executed_by: Some("arn:aws:sts::123456789012:assumed-role/demo/engineer".to_owned()),
        ..AutomationExecution::default()
    };
    let mut ok = exec(DEMO_EXEC_SUCCESS, DEMO_DOC_RESTART, "Success", 100);
    ok.outputs
        .insert("Restart.State".to_owned(), vec!["running".to_owned()]);
    let mut bad = exec(DEMO_EXEC_FAILED, DEMO_DOC_PATCH, "Failed", 300);
    bad.failure_message = Some(
        "Step fails when it is Execution. Failure message: instance i-0123456789abcdef0 did not return to running within 30 minutes."
            .to_owned(),
    );
    let mut failed_step = step("InstallPatches", "aws:runCommand", "Failed", 330);
    failed_step.failure_message = bad.failure_message.clone();
    let mut running = exec(DEMO_EXEC_RUNNING, DEMO_DOC_RESTART, "InProgress", 500);
    running.end = None;
    let mut child = exec(DEMO_EXEC_CHILD, "AWS-RestartEC2Instance", "Success", 310);
    child.parent_execution_id = Some(DEMO_EXEC_FAILED.to_owned());
    let executions = vec![
        FakeExecution {
            base: ok,
            frames: vec![(
                "Success".to_owned(),
                vec![
                    step("Stop", "aws:changeInstanceState", "Success", 100),
                    step("Start", "aws:changeInstanceState", "Success", 130),
                    step("Verify", "aws:assertAwsResourceProperty", "Success", 160),
                ],
            )],
            polls: 0,
            client_token: None,
        },
        FakeExecution {
            base: bad,
            frames: vec![(
                "Failed".to_owned(),
                vec![
                    step("Scan", "aws:runCommand", "Success", 300),
                    failed_step,
                    step("Report", "aws:executeScript", "Cancelled", 400),
                ],
            )],
            polls: 0,
            client_token: None,
        },
        FakeExecution {
            base: running,
            frames: vec![
                (
                    "InProgress".to_owned(),
                    vec![
                        step("Stop", "aws:changeInstanceState", "InProgress", 500),
                        step("Start", "aws:changeInstanceState", "Pending", 0),
                    ],
                ),
                (
                    "InProgress".to_owned(),
                    vec![
                        step("Stop", "aws:changeInstanceState", "Success", 500),
                        step("Start", "aws:changeInstanceState", "InProgress", 530),
                    ],
                ),
                (
                    "Success".to_owned(),
                    vec![
                        step("Stop", "aws:changeInstanceState", "Success", 500),
                        step("Start", "aws:changeInstanceState", "Success", 530),
                    ],
                ),
            ],
            polls: 0,
            client_token: None,
        },
        FakeExecution {
            base: child,
            frames: vec![(
                "Success".to_owned(),
                vec![step("Restart", "aws:changeInstanceState", "Success", 310)],
            )],
            polls: 0,
            client_token: None,
        },
    ];
    AutomationState {
        docs,
        command_docs: demo_command_docs(),
        executions,
        ..AutomationState::default()
    }
}
/// Run Command documents of the demo: the dedicated ones, two utility documents of Amazon and one
/// document of the account with allowed values and a pattern.
fn demo_command_docs() -> Vec<FakeCommandDoc> {
    let all = || ["Windows", "Linux", "MacOS"].map(str::to_owned).to_vec();
    let doc =
        |name: &str, owner: &str, platforms: Vec<String>, description: &str, content: Value| {
            FakeCommandDoc {
                name: name.to_owned(),
                owner: owner.to_owned(),
                platforms,
                description: description.to_owned(),
                content,
            }
        };
    vec![
        doc(
            "AWS-RunShellScript",
            "Amazon",
            vec!["Linux".to_owned(), "MacOS".to_owned()],
            "Run shell commands.",
            json!({"schemaVersion": "2.2", "description": "Run shell commands.", "parameters": {
                "commands": {"type": "StringList", "description": "The commands to run."},
                "workingDirectory": {"type": "String", "description": "Working directory.", "default": ""},
                "executionTimeout": {"type": "String", "description": "Seconds before the command times out.", "default": "3600", "allowedPattern": "([1-9][0-9]{0,6})"}
            }, "mainSteps": []}),
        ),
        doc(
            "AWS-RunPatchBaseline",
            "Amazon",
            all(),
            "Scan or install patches with the patch baseline.",
            json!({"schemaVersion": "1.2", "description": "Scan or install patches.", "parameters": {
                "Operation": {"type": "String", "description": "Scan or Install.", "allowedValues": ["Scan", "Install"]},
                "RebootOption": {"type": "String", "description": "Reboot behaviour.", "allowedValues": ["RebootIfNeeded", "NoReboot"], "default": "RebootIfNeeded"},
                "SnapshotId": {"type": "String", "description": "Patch snapshot ID.", "default": ""}
            }, "mainSteps": []}),
        ),
        doc(
            "AWS-ConfigureAWSPackage",
            "Amazon",
            vec!["Windows".to_owned(), "Linux".to_owned()],
            "Install or uninstall a distributor package.",
            json!({"schemaVersion": "2.2", "description": "Install or uninstall a distributor package.", "parameters": {
                "action": {"type": "String", "description": "Install or Uninstall.", "allowedValues": ["Install", "Uninstall"]},
                "name": {"type": "String", "description": "Package name.", "allowedPattern": "^[a-zA-Z0-9/_.-]+$"},
                "version": {"type": "String", "description": "Package version. Empty means the latest.", "default": ""},
                "installationType": {"type": "String", "description": "How to install.", "allowedValues": ["Uninstall and reinstall", "In-place update"], "default": "Uninstall and reinstall"},
                "additionalArguments": {"type": "StringMap", "description": "Extra arguments as a JSON object.", "default": "{}"}
            }, "mainSteps": []}),
        ),
        doc(
            "AWS-UpdateSSMAgent",
            "Amazon",
            all(),
            "Update the SSM Agent.",
            json!({"schemaVersion": "1.2", "description": "Update the SSM Agent.", "parameters": {
                "version": {"type": "String", "description": "Agent version. Empty means the latest.", "default": ""},
                "allowDowngrade": {"type": "String", "description": "Allow an older version.", "allowedValues": ["true", "false"], "default": "false"}
            }, "mainSteps": []}),
        ),
        doc(
            "SpiceConex-Demo-Maintenance",
            "123456789012",
            vec!["Linux".to_owned()],
            "Routine maintenance of the demo servers.",
            json!({"schemaVersion": "2.2", "description": "Routine maintenance of the demo servers.", "parameters": {
                "Task": {"type": "String", "description": "What to do.", "allowedValues": ["Rotate logs", "Clear cache", "Restart service"]},
                "Service": {"type": "String", "description": "Service name (lower case, digits, dash).", "default": "nginx", "allowedPattern": "^[a-z0-9-]+$"},
                "Environments": {"type": "StringList", "description": "Environment names, one per line.", "minItems": 1, "maxItems": 5, "default": "dev"},
                "DryRun": {"type": "Boolean", "description": "Report only.", "default": false}
            }, "mainSteps": []}),
        ),
    ]
}

fn not_found(text: &str) -> AppError {
    AppError::not_found(text)
}

impl AutomationState {
    pub fn fail(&self, action: &str) -> Option<AppError> {
        self.errors
            .iter()
            .find(|(a, _)| a == action)
            .map(|(_, e)| e.clone())
    }

    pub fn list_docs(
        &self,
        account: &str,
        owner: DocOwner,
        token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        if let Some(e) = self.fail("ssm:ListDocuments").or_else(|| self.throttled()) {
            return Err(e);
        }
        let all: Vec<&FakeDoc> = self
            .docs
            .iter()
            .filter(|d| match owner {
                DocOwner::Amazon => d.owner == "Amazon",
                DocOwner::SelfOwned => d.owner == account,
                // Like AWS, `Private` returns the own documents too; the service drops them.
                DocOwner::Shared => d.owner != "Amazon",
                DocOwner::Public | DocOwner::ThirdParty => false,
                DocOwner::All => true,
            })
            .collect();
        let start: usize = token.and_then(|t| t.parse().ok()).unwrap_or(0);
        let end = (start + self.page_size).min(all.len());
        Ok(AutomationDocsPage {
            items: all[start.min(end)..end]
                .iter()
                .map(|d| AutomationDocSummary {
                    name: d.name.clone(),
                    owner: d.owner.clone(),
                    document_version: d.version.clone(),
                    platform_types: vec!["Linux".to_owned(), "Windows".to_owned()],
                })
                .collect(),
            next_token: (end < all.len()).then(|| end.to_string()),
        })
    }

    pub fn list_command_docs(
        &self,
        account: &str,
        owner: DocOwner,
        token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        if let Some(e) = self.fail("ssm:ListDocuments").or_else(|| self.throttled()) {
            return Err(e);
        }
        let all: Vec<&FakeCommandDoc> = self
            .command_docs
            .iter()
            .filter(|d| match owner {
                DocOwner::Amazon => d.owner == "Amazon",
                DocOwner::SelfOwned => d.owner == account,
                DocOwner::Shared => d.owner != "Amazon",
                DocOwner::Public | DocOwner::ThirdParty => false,
                DocOwner::All => true,
            })
            .collect();
        let start: usize = token.and_then(|t| t.parse().ok()).unwrap_or(0);
        let end = (start + self.page_size).min(all.len());
        Ok(AutomationDocsPage {
            items: all[start.min(end)..end]
                .iter()
                .map(|d| AutomationDocSummary {
                    name: d.name.clone(),
                    owner: d.owner.clone(),
                    document_version: "3".to_owned(),
                    platform_types: d.platforms.clone(),
                })
                .collect(),
            next_token: (end < all.len()).then(|| end.to_string()),
        })
    }
    pub fn describe_command(
        &self,
        name: &str,
        version: &str,
    ) -> Result<AutomationDocument, AppError> {
        self.describe_calls.set(self.describe_calls.get() + 1);
        if let Some(e) = self.fail("ssm:DescribeDocument") {
            return Err(e);
        }
        let short = name.rsplit('/').next().unwrap_or(name);
        let d = self
            .command_docs
            .iter()
            .find(|d| d.name == short)
            .ok_or_else(|| not_found("The document is not available in this account or Region"))?;
        if version != "$DEFAULT" && version != "$LATEST" && version != "3" {
            return Err(AppError::validation(
                "The document version no longer exists",
            ));
        }
        let content = if self.fail("ssm:GetDocument").is_some() {
            None
        } else {
            Some(d.content.to_string())
        };
        let schema: DocumentSchema =
            parse_document_content(&d.content.to_string()).unwrap_or_default();
        let described_params = schema
            .parameters
            .iter()
            .map(|p| {
                let t = match p.kind {
                    ParamKind::StringList | ParamKind::InstanceIdList => "StringList",
                    ParamKind::Boolean => "Boolean",
                    ParamKind::StringMap => "StringMap",
                    _ => "String",
                };
                ParamSpec::basic(&p.name, t, &p.description, p.default.as_deref())
            })
            .collect();
        Ok(AutomationDocument {
            name: d.name.clone(),
            version: "3".to_owned(),
            hash: "0".repeat(64),
            hash_type: "Sha256".to_owned(),
            document_type: "Command".to_owned(),
            owner: d.owner.clone(),
            status: "Active".to_owned(),
            description: d.description.clone(),
            platform_types: d.platforms.clone(),
            described_params,
            content,
        })
    }
    pub fn describe(&self, name: &str, version: &str) -> Result<AutomationDocument, AppError> {
        if let Some(e) = self.fail("ssm:DescribeDocument") {
            return Err(e);
        }
        let short = name.rsplit('/').next().unwrap_or(name);
        let d =
            self.docs.iter().find(|d| d.name == short).ok_or_else(|| {
                not_found("The document is not available in this account or Region")
            })?;
        if version != "$DEFAULT" && version != "$LATEST" && version != d.version {
            return Err(AppError::validation(
                "The document version no longer exists",
            ));
        }
        let content = if self.fail("ssm:GetDocument").is_some() {
            None
        } else {
            Some(d.content.to_string())
        };
        let schema: DocumentSchema =
            parse_document_content(&d.content.to_string()).unwrap_or_default();
        let described_params = schema
            .parameters
            .iter()
            .map(|p| {
                let t = match p.kind {
                    ParamKind::StringList | ParamKind::InstanceIdList => "StringList",
                    _ => "String",
                };
                ParamSpec::basic(&p.name, t, &p.description, p.default.as_deref())
            })
            .collect();
        Ok(AutomationDocument {
            name: d.name.clone(),
            version: d.version.clone(),
            hash: "0".repeat(64),
            hash_type: "Sha256".to_owned(),
            document_type: "Automation".to_owned(),
            owner: d.owner.clone(),
            status: "Active".to_owned(),
            description: d.description.clone(),
            platform_types: vec!["Linux".to_owned()],
            described_params,
            content,
        })
    }

    pub fn start(&mut self, request: &StartAutomationRequest) -> Result<String, AppError> {
        self.started.push(request.clone());
        if let Some(e) = self.fail("ssm:StartAutomationExecution") {
            return Err(e);
        }
        let failure = (!self.start_failures.is_empty()).then(|| self.start_failures.remove(0));
        let existing = self
            .executions
            .iter()
            .find(|x| x.client_token.as_deref() == Some(&request.client_token))
            .map(|x| x.base.execution_id.clone());
        // Idempotent: the same token gives the execution that already exists.
        let id = match existing {
            Some(id) => Some(id),
            None if matches!(failure, Some((_, false))) => None,
            None => {
                self.counter += 1;
                let id = format!("0bbbbbbb-0000-4000-8000-{:012x}", self.counter);
                self.executions.push(FakeExecution {
                    base: AutomationExecution {
                        execution_id: id.clone(),
                        document_name: request.document_name.clone(),
                        document_version: request.document_version.clone(),
                        status: "InProgress".to_owned(),
                        start: ts(900),
                        ..AutomationExecution::default()
                    },
                    frames: vec![
                        (
                            "InProgress".to_owned(),
                            vec![step("Run", "aws:executeScript", "InProgress", 900)],
                        ),
                        (
                            "Success".to_owned(),
                            vec![step("Run", "aws:executeScript", "Success", 900)],
                        ),
                    ],
                    polls: 0,
                    client_token: Some(request.client_token.clone()),
                });
                Some(id)
            }
        };
        match (failure, id) {
            (Some((e, _)), _) => Err(e),
            (None, Some(id)) => Ok(id),
            (None, None) => Err(AppError::internal("Unexpected fake state")),
        }
    }
    pub fn get(&mut self, id: &str) -> Result<AutomationExecution, AppError> {
        if let Some(e) = self.fail("ssm:GetAutomationExecution") {
            return Err(e);
        }
        let x = self
            .executions
            .iter_mut()
            .find(|x| x.base.execution_id == id)
            .ok_or_else(|| not_found("The execution was not found"))?;
        x.polls += 1;
        Ok(x.current())
    }

    pub fn steps(&self, id: &str, _token: Option<&str>) -> Result<AutomationStepsPage, AppError> {
        if let Some(e) = self.fail("ssm:DescribeAutomationStepExecutions") {
            return Err(e);
        }
        let x = self
            .executions
            .iter()
            .find(|x| x.base.execution_id == id)
            .ok_or_else(|| not_found("The execution was not found"))?;
        Ok(AutomationStepsPage {
            items: x
                .frames
                .get(x.frame())
                .map(|f| f.1.clone())
                .unwrap_or_default(),
            next_token: None,
        })
    }

    pub fn list(
        &self,
        req: &ListAutomationExecutionsRequest,
    ) -> Result<AutomationExecutionsPage, AppError> {
        if let Some(e) = self.fail("ssm:DescribeAutomationExecutions") {
            return Err(e);
        }
        let mut all: Vec<AutomationExecution> = self
            .executions
            .iter()
            .map(|x| {
                // A listing shows the status the execution would have on the next get.
                let mut e = x.clone();
                e.polls = e.polls.max(1);
                e.current()
            })
            .filter(|e| req.statuses.is_empty() || req.statuses.contains(&e.status))
            .filter(|e| {
                req.document_prefix
                    .as_deref()
                    .is_none_or(|p| e.document_name.starts_with(p))
            })
            .collect();
        all.sort_by_key(|e| std::cmp::Reverse(e.start));
        let start: usize = req
            .next_token
            .as_deref()
            .and_then(|t| t.parse().ok())
            .unwrap_or(0);
        let end = (start + self.page_size).min(all.len());
        Ok(AutomationExecutionsPage {
            items: all[start.min(end)..end].to_vec(),
            next_token: (end < all.len()).then(|| end.to_string()),
        })
    }

    pub fn stop(&mut self, id: &str) -> Result<(), AppError> {
        self.stopped.push(id.to_owned());
        if let Some(e) = self.fail("ssm:StopAutomationExecution") {
            return Err(e);
        }
        let x = self
            .executions
            .iter_mut()
            .find(|x| x.base.execution_id == id)
            .ok_or_else(|| not_found("The execution was not found"))?;
        let mut steps = x.current_steps();
        if let Some(s) = steps.iter_mut().find(|s| s.status == "InProgress") {
            "Cancelled".clone_into(&mut s.status);
        }
        x.frames = vec![
            ("Cancelling".to_owned(), steps.clone()),
            ("Cancelled".to_owned(), steps),
        ];
        x.polls = 0;
        Ok(())
    }
}

impl FakeExecution {
    fn current_steps(&self) -> Vec<AutomationStep> {
        self.frames
            .get(self.frame())
            .map(|f| f.1.clone())
            .unwrap_or_default()
    }
}
