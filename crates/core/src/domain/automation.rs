//! Automation runbooks (M20, ADR-0018): document schema, parameter validation and encoding, the
//! stored plan, status mapping and the display models. No I/O. Parameters reach AWS only through
//! `StartAutomationExecution` with `Mode` Auto, no targets or locations and one idempotency token
//! per plan. Parameter values are the user's own input: they are shown on the review screen and
//! never written to the audit file (names and a SHA-256 only).
use super::context::{Context, Generation};
use super::remote_exec::{normalise_status, parameters_sha256, PlanId, PLAN_TTL};
use super::validate::validate_node_id;
use crate::error::AppError;
use crate::redact::redact;
use regex::RegexBuilder;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use time::OffsetDateTime;

pub const ASSUME_ROLE_PARAMETER: &str = "AutomationAssumeRole";
pub const MAX_PARAMETERS: usize = 50;
/// Longest text of one parameter value (one list item, one JSON text).
pub const MAX_VALUE_CHARS: usize = 4096;
pub const MAX_JSON_CHARS: usize = 16 * 1024;
pub const MAX_LIST_ITEMS: usize = 100;
pub const MAX_SEARCH_CHARS: usize = 128;
pub const MAX_PLANS: usize = 5;
/// Stored text longer than this is cut in the display models.
pub const SHOWN_TEXT_CHARS: usize = 2000;
pub const MAX_SHOWN_OUTPUTS: usize = 50;
pub const MAX_STEP_PAGES: usize = 5;
/// Pages of 50 read for one list: 5,000 runbooks. A longer listing returns a token.
pub const MAX_DOC_PAGES_PER_CALL: usize = 100;
/// Pages one list call reads. Without a search text it is one: the UI asks for the next page and
/// shows progress, so a call never sends a burst of `ListDocuments` requests (AWS throttles them
/// at a low rate). With a search text the call reads on until it has matches, up to this many.
pub const SEARCH_PAGES_PER_CALL: usize = 10;
pub const MAX_RECENT_VIEWS: usize = 20;
pub const PLAN_LIFETIME: time::Duration = PLAN_TTL;
pub const CANCEL_TEXT: &str =
    "Cancel is a request. AWS gives no guarantee that the execution or a running step stops.";
pub const EFFECT_TEXT: &str = "Runs the runbook in this account and Region. What it changes depends on the runbook steps. With an AutomationAssumeRole the steps use that role, otherwise the permissions of the caller shown above.";
pub const CLOUDTRAIL_NOTE: &str =
    "CloudTrail records the StartAutomationExecution call and its parameters in this account.";
pub const OUTCOME_UNKNOWN_TEXT: &str = "The start request may or may not have reached AWS. Open Recent executions to check. Nothing was sent twice with a different token.";
/// Execution statuses that mean "something went wrong", for the problems filter.
pub const PROBLEM_STATUSES: [&str; 5] = [
    "Failed",
    "TimedOut",
    "Cancelled",
    "CompletedWithFailure",
    "Rejected",
];
/// Statuses the status filter offers (AWS API reference, AutomationExecutionStatus).
pub const FILTER_STATUSES: [&str; 12] = [
    "Pending",
    "InProgress",
    "Waiting",
    "Success",
    "TimedOut",
    "Cancelling",
    "Cancelled",
    "Failed",
    "PendingApproval",
    "RunbookInProgress",
    "CompletedWithSuccess",
    "CompletedWithFailure",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn perr(name: &str, text: &str) -> AppError {
    AppError::validation(&format!("Parameter {}: {text}", redact(name)))
}

// ------------------------------------------------------------------ names and ids

/// A document name or ARN: 3 to 256 characters of letters, digits and `_-.:/`.
pub fn validate_document_name(name: &str) -> Result<(), AppError> {
    let ok = (3..=256).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '/'));
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid document name"))
    }
}

/// `$DEFAULT`, `$LATEST` or a number without a leading zero.
pub fn validate_version_choice(v: &str) -> Result<(), AppError> {
    if v == "$DEFAULT" || v == "$LATEST" || is_numeric_version(v) {
        Ok(())
    } else {
        Err(AppError::validation("Invalid document version"))
    }
}

pub fn is_numeric_version(v: &str) -> bool {
    !v.is_empty() && v.len() <= 10 && !v.starts_with('0') && v.bytes().all(|b| b.is_ascii_digit())
}

/// Automation execution IDs are lower-case UUIDs.
pub fn validate_execution_id(id: &str) -> Result<(), AppError> {
    PlanId::parse(id)
        .map(|_| ())
        .map_err(|_| AppError::validation("Invalid execution ID"))
}

pub fn validate_search(text: &str) -> Result<(), AppError> {
    if text.chars().count() > MAX_SEARCH_CHARS || text.chars().any(char::is_control) {
        Err(AppError::validation("Invalid search text"))
    } else {
        Ok(())
    }
}

/// An opaque page token from AWS: bounded, printable.
pub fn validate_page_token(token: &str) -> Result<(), AppError> {
    if token.is_empty() || token.len() > 4096 || token.chars().any(char::is_control) {
        Err(AppError::validation("Invalid page token"))
    } else {
        Ok(())
    }
}

pub fn validate_status_filter(s: &str) -> Result<(), AppError> {
    if FILTER_STATUSES.contains(&s) {
        Ok(())
    } else {
        Err(AppError::validation("Unknown status filter"))
    }
}

/// Documents shared by another account must be addressed by ARN.
pub fn api_document_name(name: &str, owner: &str, own_account: &str, region: &str) -> String {
    let shared = owner.len() == 12
        && owner.bytes().all(|b| b.is_ascii_digit())
        && owner != own_account
        && !name.starts_with("arn:");
    if !shared {
        return name.to_owned();
    }
    let partition = if region.starts_with("cn-") {
        "aws-cn"
    } else if region.starts_with("us-gov-") {
        "aws-us-gov"
    } else {
        "aws"
    };
    format!("arn:{partition}:ssm:{region}:{owner}:document/{name}")
}

// ------------------------------------------------------------------ owners

/// Who owns the documents to list. The `Owner` filter of `ListDocuments` accepts only `Amazon`,
/// `Private`, `Public`, `Self` and `ThirdParty` (API_DocumentKeyValuesFilter), so "shared with me"
/// is `Private` minus the account's own documents, and "all" sends no `Owner` filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocOwner {
    Amazon,
    SelfOwned,
    /// Documents other accounts shared with this one (`Owner=Private`, own documents removed).
    Shared,
    Public,
    ThirdParty,
    All,
}
impl DocOwner {
    pub fn parse(s: &str) -> Result<Self, AppError> {
        match s.to_ascii_lowercase().as_str() {
            "amazon" => Ok(Self::Amazon),
            "self" => Ok(Self::SelfOwned),
            "shared" => Ok(Self::Shared),
            "public" => Ok(Self::Public),
            "thirdparty" => Ok(Self::ThirdParty),
            "all" => Ok(Self::All),
            _ => Err(AppError::validation(
                "Owner must be Amazon, Self, Shared, Public, ThirdParty or All",
            )),
        }
    }
    /// Value of the `Owner` filter of `ListDocuments`, or `None` for no `Owner` filter.
    pub fn filter_value(self) -> Option<&'static str> {
        match self {
            Self::Amazon => Some("Amazon"),
            Self::SelfOwned => Some("Self"),
            Self::Shared => Some("Private"),
            Self::Public => Some("Public"),
            Self::ThirdParty => Some("ThirdParty"),
            Self::All => None,
        }
    }
    /// Whether a document of `owner` belongs in this listing. `Shared` drops the account's own
    /// documents, which `Owner=Private` also returns.
    pub fn keeps(self, owner: &str, own_account: &str) -> bool {
        match self {
            Self::Shared => owner != own_account && owner != "Amazon",
            _ => true,
        }
    }
} // ------------------------------------------------------------------ parameter schema

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind {
    String,
    StringList,
    Boolean,
    Integer,
    MapList,
    StringMap,
    InstanceId,
    InstanceIdList,
}

impl ParamKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::StringList => "string_list",
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::MapList => "map_list",
            Self::StringMap => "string_map",
            Self::InstanceId => "instance_id",
            Self::InstanceIdList => "instance_id_list",
        }
    }

    pub fn is_list(self) -> bool {
        matches!(self, Self::StringList | Self::InstanceIdList)
    }
}

/// One declared document parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamSpec {
    pub name: String,
    /// The type text as the document declares it.
    pub declared_type: String,
    pub kind: ParamKind,
    pub description: String,
    /// Default as text (a list default is one item per line).
    pub default: Option<String>,
    pub allowed_values: Vec<String>,
    pub allowed_pattern: Option<String>,
    pub min_items: Option<usize>,
    pub max_items: Option<usize>,
}

pub fn kind_of(name: &str, declared: &str) -> ParamKind {
    let t = declared.to_ascii_lowercase();
    match t.as_str() {
        "string" if name == "InstanceId" => ParamKind::InstanceId,
        "stringlist" if name == "InstanceIds" => ParamKind::InstanceIdList,
        "aws::ec2::instance::id" => ParamKind::InstanceId,
        "list<aws::ec2::instance::id>" => ParamKind::InstanceIdList,
        "stringlist" => ParamKind::StringList,
        "boolean" => ParamKind::Boolean,
        "integer" => ParamKind::Integer,
        "maplist" => ParamKind::MapList,
        "stringmap" => ParamKind::StringMap,
        other if other.starts_with("list<") => ParamKind::StringList,
        _ => ParamKind::String,
    }
}

impl ParamSpec {
    /// What `DescribeDocument` alone tells: name, type, description and default.
    pub fn basic(name: &str, declared: &str, description: &str, default: Option<&str>) -> Self {
        Self {
            name: name.to_owned(),
            declared_type: declared.to_owned(),
            kind: kind_of(name, declared),
            description: description.to_owned(),
            default: default.map(str::to_owned),
            allowed_values: Vec::new(),
            allowed_pattern: None,
            min_items: None,
            max_items: None,
        }
    }

    pub fn required(&self) -> bool {
        self.default.is_none()
    }

    /// The default as the list of values the review shows.
    pub fn default_values(&self) -> Vec<String> {
        match &self.default {
            None => Vec::new(),
            Some(d) if self.kind.is_list() => d.lines().map(str::to_owned).collect(),
            Some(d) => vec![d.clone()],
        }
    }
}

fn default_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) if items.iter().all(Value::is_string) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

/// Description and parameters of a document, read from its JSON content.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocumentSchema {
    pub description: String,
    pub schema_version: String,
    pub parameters: Vec<ParamSpec>,
}

/// Parse the JSON content `GetDocument` returns. Parameters are ordered with
/// `AutomationAssumeRole` first, then by name.
pub fn parse_document_content(content: &str) -> Result<DocumentSchema, AppError> {
    let v: Value = serde_json::from_str(content)
        .map_err(|_| AppError::validation("The document content is not JSON"))?;
    let text = |x: Option<&Value>| x.and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut parameters = Vec::new();
    if let Some(map) = v.get("parameters").and_then(Value::as_object) {
        for (name, p) in map.iter().take(MAX_PARAMETERS) {
            let declared = text(p.get("type"));
            let mut spec = ParamSpec::basic(
                name,
                &declared,
                &text(p.get("description")),
                p.get("default").map(default_text).as_deref(),
            );
            spec.allowed_values = p
                .get("allowedValues")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(default_text).collect())
                .unwrap_or_default();
            spec.allowed_pattern = p
                .get("allowedPattern")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let count = |k: &str| {
                p.get(k)
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
            };
            spec.min_items = count("minItems");
            spec.max_items = count("maxItems");
            parameters.push(spec);
        }
    }
    parameters.sort_by(|a, b| {
        (a.name != ASSUME_ROLE_PARAMETER, &a.name).cmp(&(b.name != ASSUME_ROLE_PARAMETER, &b.name))
    });
    Ok(DocumentSchema {
        description: text(v.get("description")),
        schema_version: text(v.get("schemaVersion")),
        parameters,
    })
}

// ------------------------------------------------------------------ value validation

fn check_text(name: &str, s: &str) -> Result<(), AppError> {
    if s.chars().count() > MAX_VALUE_CHARS {
        return Err(perr(name, "the value is too long"));
    }
    if s.chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(perr(name, "the value has a control character"));
    }
    Ok(())
}

fn check_allowed(spec: &ParamSpec, item: &str) -> Result<(), AppError> {
    if !spec.allowed_values.is_empty() && !spec.allowed_values.iter().any(|a| a == item) {
        return Err(perr(
            &spec.name,
            &format!("must be one of: {}", spec.allowed_values.join(", ")),
        ));
    }
    if let Some(p) = &spec.allowed_pattern {
        // A pattern the local engine cannot compile (look-around, for example) is left to AWS.
        if let Ok(re) = RegexBuilder::new(p).size_limit(1 << 20).build() {
            if !re.is_match(item) {
                return Err(perr(
                    &spec.name,
                    &format!("does not match the allowed pattern {}", redact(p)),
                ));
            }
        }
    }
    Ok(())
}

/// Validate the user's text for one parameter and encode it as the list of strings the API takes.
/// A list parameter is one item per line, MapList and StringMap are JSON text sent as one string.
/// The text must not be empty: the caller handles defaults.
pub fn encode_value(spec: &ParamSpec, input: &str) -> Result<Vec<String>, AppError> {
    check_text(&spec.name, input)?;
    match spec.kind {
        ParamKind::String | ParamKind::InstanceId => {
            let v = input.trim_end_matches(['\r', '\n']).to_owned();
            if spec.kind == ParamKind::InstanceId {
                validate_node_id(v.trim())
                    .map_err(|_| perr(&spec.name, "not a valid instance ID"))?;
                return Ok(vec![v.trim().to_owned()]);
            }
            check_allowed(spec, &v)?;
            Ok(vec![v])
        }
        ParamKind::StringList | ParamKind::InstanceIdList => {
            let items: Vec<String> = input
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            if items.is_empty() {
                return Err(perr(&spec.name, "needs at least one item"));
            }
            if items.len() > MAX_LIST_ITEMS {
                return Err(perr(&spec.name, "has too many items"));
            }
            if spec.min_items.is_some_and(|n| items.len() < n) {
                return Err(perr(&spec.name, "has fewer items than the document allows"));
            }
            if spec.max_items.is_some_and(|n| items.len() > n) {
                return Err(perr(&spec.name, "has more items than the document allows"));
            }
            for i in &items {
                if spec.kind == ParamKind::InstanceIdList {
                    validate_node_id(i).map_err(|_| perr(&spec.name, "not a valid instance ID"))?;
                } else {
                    check_text(&spec.name, i)?;
                    check_allowed(spec, i)?;
                }
            }
            Ok(items)
        }
        ParamKind::Boolean => match input.trim().to_ascii_lowercase().as_str() {
            "true" => Ok(vec!["true".to_owned()]),
            "false" => Ok(vec!["false".to_owned()]),
            _ => Err(perr(&spec.name, "must be true or false")),
        },
        ParamKind::Integer => {
            let n: i64 = input
                .trim()
                .parse()
                .map_err(|_| perr(&spec.name, "must be a whole number"))?;
            let text = n.to_string();
            check_allowed(spec, &text)?;
            Ok(vec![text])
        }
        ParamKind::MapList | ParamKind::StringMap => {
            if input.chars().count() > MAX_JSON_CHARS {
                return Err(perr(&spec.name, "the JSON text is too long"));
            }
            let v: Value =
                serde_json::from_str(input).map_err(|_| perr(&spec.name, "must be valid JSON"))?;
            let ok = match spec.kind {
                ParamKind::MapList => v.as_array().is_some_and(|a| a.iter().all(Value::is_object)),
                _ => v.is_object(),
            };
            if !ok {
                return Err(perr(
                    &spec.name,
                    if spec.kind == ParamKind::MapList {
                        "must be a JSON array of objects"
                    } else {
                        "must be a JSON object"
                    },
                ));
            }
            // The compact form is what is sent and what the review shows.
            Ok(vec![v.to_string()])
        }
    }
}

/// Parameters of a plan: what is sent and what AWS fills from defaults.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuiltParameters {
    pub sent: BTreeMap<String, Vec<String>>,
    pub defaulted: Vec<(String, Vec<String>)>,
}

/// Match the user's `(name, text)` pairs with the schema. A name that is not declared, a
/// repeated name and a missing required value are errors. A blank value uses the default.
pub fn build_parameters(
    specs: &[ParamSpec],
    inputs: &[(String, String)],
) -> Result<BuiltParameters, AppError> {
    if inputs.len() > MAX_PARAMETERS {
        return Err(AppError::validation("Too many parameters"));
    }
    let mut given: BTreeMap<&str, &str> = BTreeMap::new();
    for (n, v) in inputs {
        if !specs.iter().any(|s| &s.name == n) {
            return Err(AppError::validation(&format!(
                "The document has no parameter {}",
                redact(n)
            )));
        }
        if given.insert(n, v).is_some() {
            return Err(AppError::validation("A parameter was given twice"));
        }
    }
    let mut out = BuiltParameters::default();
    for spec in specs {
        let text = given.get(spec.name.as_str()).copied().unwrap_or_default();
        if text.trim().is_empty() {
            if spec.default.is_some() {
                out.defaulted
                    .push((spec.name.clone(), spec.default_values()));
            } else {
                return Err(perr(&spec.name, "is required"));
            }
        } else {
            out.sent
                .insert(spec.name.clone(), encode_value(spec, text)?);
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ plan

/// The immutable plan the backend stores. `execute` takes only its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationPlan {
    pub id: PlanId,
    pub created: OffsetDateTime,
    pub expires: OffsetDateTime,
    pub generation: Generation,
    pub context: Context,
    /// Name or ARN as sent.
    pub document_name: String,
    pub document_owner: String,
    /// Numeric version resolved at plan time. Never `$LATEST` or `$DEFAULT`.
    pub document_version: String,
    pub document_hash: String,
    pub document_hash_type: String,
    pub description: String,
    pub parameters: BTreeMap<String, Vec<String>>,
    pub defaulted: Vec<(String, Vec<String>)>,
    pub assume_role_declared: bool,
    /// The role the runbook assumes: the given value, else a non-empty default.
    pub assume_role: Option<String>,
    /// Idempotency token of `StartAutomationExecution`, one per plan.
    pub client_token: String,
}

impl AutomationPlan {
    pub fn parameters_sha256(&self) -> String {
        parameters_sha256(&self.parameters)
    }

    /// SHA-256 of everything that is sent.
    pub fn plan_hash(&self) -> String {
        let mut h = Sha256::new();
        for part in [
            self.document_name.as_str(),
            self.document_version.as_str(),
            self.document_hash.as_str(),
            self.document_hash_type.as_str(),
            self.client_token.as_str(),
            &self.parameters_sha256(),
        ] {
            h.update(part.len().to_string().as_bytes());
            h.update(b":");
            h.update(part.as_bytes());
        }
        hex(&h.finalize())
    }

    pub fn is_expired(&self, now: OffsetDateTime) -> bool {
        now >= self.expires
    }

    pub fn view(&self, now: OffsetDateTime) -> AutomationPlanView {
        let shown = |values: &[String]| -> (Vec<String>, bool) {
            let r: Vec<String> = values.iter().map(|v| redact(v)).collect();
            let changed = r != values;
            (r, changed)
        };
        let mut parameters: Vec<AutomationParamView> = self
            .parameters
            .iter()
            .map(|(name, values)| {
                let (values, redacted) = shown(values);
                AutomationParamView {
                    name: name.clone(),
                    values,
                    from_default: false,
                    redacted,
                }
            })
            .collect();
        parameters.extend(self.defaulted.iter().map(|(name, values)| {
            let (values, redacted) = shown(values);
            AutomationParamView {
                name: name.clone(),
                values,
                from_default: true,
                redacted,
            }
        }));
        parameters.sort_by(|a, b| a.name.cmp(&b.name));
        AutomationPlanView {
            plan_id: self.id.as_str().to_owned(),
            account_id: self.context.account_id.clone(),
            region: self.context.region.as_str().to_owned(),
            principal_arn: crate::redact::redact_name(&self.context.principal_arn),
            production: self.context.production,
            matched_pattern: self.context.matched_pattern.clone(),
            document_name: self.document_name.clone(),
            document_owner: crate::redact::redact_name(&self.document_owner),
            document_version: self.document_version.clone(),
            document_hash: self.document_hash.clone(),
            document_hash_type: crate::redact::redact_name(&self.document_hash_type),
            description: cut(&crate::redact::redact_name(&self.description)),
            mode: "Auto".to_owned(),
            parameters,
            assume_role_declared: self.assume_role_declared,
            assume_role: self.assume_role.as_deref().map(redact),
            client_token: self.client_token.clone(),
            effect_text: EFFECT_TEXT.to_owned(),
            cancel_text: CANCEL_TEXT.to_owned(),
            cloudtrail_note: CLOUDTRAIL_NOTE.to_owned(),
            expires_in_seconds: (self.expires - now).whole_seconds().max(0),
        }
    }
}

fn cut(s: &str) -> String {
    s.chars().take(SHOWN_TEXT_CHARS).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutomationParamView {
    pub name: String,
    pub values: Vec<String>,
    /// True when the value is the document default, which AWS applies.
    pub from_default: bool,
    pub redacted: bool,
}

/// Everything the review screen shows. No secret type is reachable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutomationPlanView {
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
    pub parameters: Vec<AutomationParamView>,
    /// True when the document declares `AutomationAssumeRole`.
    pub assume_role_declared: bool,
    pub assume_role: Option<String>,
    pub client_token: String,
    pub effect_text: String,
    pub cancel_text: String,
    pub cloudtrail_note: String,
    pub expires_in_seconds: i64,
}

// ------------------------------------------------------------------ statuses

/// Terminal execution and step statuses (AWS API reference, AutomationExecutionStatus). Unknown
/// strings are not terminal, so polling continues.
pub fn is_execution_terminal(status: &str) -> bool {
    matches!(
        normalise_status(status).as_str(),
        "success"
            | "timedout"
            | "cancelled"
            | "failed"
            | "rejected"
            | "revoked"
            | "completedwithsuccess"
            | "completedwithfailure"
            | "exited"
    )
}

/// `ok`, `running`, `failed`, `cancelled` or `unknown`. The AWS string is always shown beside it.
pub fn status_chip(status: &str) -> &'static str {
    match normalise_status(status).as_str() {
        "success" | "completedwithsuccess" => "ok",
        "failed" | "timedout" | "completedwithfailure" | "rejected" | "revoked" => "failed",
        "cancelled" | "exited" => "cancelled",
        "pending"
        | "inprogress"
        | "waiting"
        | "cancelling"
        | "pendingapproval"
        | "approved"
        | "scheduled"
        | "runbookinprogress"
        | "pendingchangecalendaroverride"
        | "changecalendaroverrideapproved"
        | "changecalendaroverriderejected" => "running",
        _ => "unknown",
    }
}

// ------------------------------------------------------------------ display models

/// A document in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocSummaryView {
    pub name: String,
    /// The name to use in later calls: an ARN for a document shared by another account.
    pub api_name: String,
    pub owner: String,
    pub version: String,
    pub platform_types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocListView {
    pub items: Vec<DocSummaryView>,
    pub next_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParamSpecView {
    pub name: String,
    pub declared_type: String,
    pub kind: String,
    pub description: String,
    pub default: Option<String>,
    pub allowed_values: Vec<String>,
    pub allowed_pattern: Option<String>,
    pub required: bool,
}

impl From<&ParamSpec> for ParamSpecView {
    fn from(p: &ParamSpec) -> Self {
        Self {
            name: crate::redact::redact_name(&p.name),
            declared_type: crate::redact::redact_name(&p.declared_type),
            kind: p.kind.name().to_owned(),
            description: cut(&crate::redact::redact_name(&p.description)),
            default: p.default.as_deref().map(|d| cut(&redact(d))),
            allowed_values: p
                .allowed_values
                .iter()
                .map(|v| crate::redact::redact_name(v))
                .collect(),
            allowed_pattern: p.allowed_pattern.as_deref().map(redact),
            required: p.required(),
        }
    }
}

/// A described document with its parameter schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocView {
    pub name: String,
    pub owner: String,
    pub version: String,
    pub status: String,
    pub description: String,
    pub schema_version: String,
    pub platform_types: Vec<String>,
    pub parameters: Vec<ParamSpecView>,
    /// True when the content could not be read (GetDocument denied): types come from
    /// `DescribeDocument`, and allowed values and patterns are checked by AWS only.
    pub schema_limited: bool,
    pub assume_role_declared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepView {
    pub name: String,
    pub action: String,
    pub status: String,
    pub chip: String,
    pub terminal: bool,
    pub start: Option<String>,
    pub end: Option<String>,
    pub failure_message: Option<String>,
    pub outputs: Vec<(String, String)>,
}

/// One execution, in the list or in the monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExecutionView {
    pub execution_id: String,
    pub parent_execution_id: Option<String>,
    pub document_name: String,
    pub document_version: String,
    pub status: String,
    pub chip: String,
    pub terminal: bool,
    pub failure_message: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub executed_by: Option<String>,
    pub current_step: Option<String>,
    pub current_action: Option<String>,
    pub outputs: Vec<(String, String)>,
    pub steps: Vec<StepView>,
    /// A message for the step panel when `DescribeAutomationStepExecutions` failed.
    pub steps_error: Option<String>,
    pub cancel_requested: bool,
    pub started_here: bool,
    /// Read calls made for this execution.
    pub calls: u32,
    pub next_poll_seconds: i64,
    pub denied_action: Option<crate::error::DeniedAction>,
    pub notice: Option<String>,
    pub cancel_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExecutionListView {
    pub items: Vec<ExecutionView>,
    pub next_token: Option<String>,
}

pub fn flatten_outputs(m: &BTreeMap<String, Vec<String>>) -> Vec<(String, String)> {
    m.iter()
        .take(MAX_SHOWN_OUTPUTS)
        .map(|(k, v)| (redact(k), cut(&redact(&v.join("\n")))))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn spec(name: &str, t: &str) -> ParamSpec {
        ParamSpec::basic(name, t, "", None)
    }

    #[test]
    fn content_is_parsed_with_assume_role_first() {
        let c = r#"{"schemaVersion":"0.3","description":"d","parameters":{
          "Zeta":{"type":"String","default":"a","allowedValues":["a","b"]},
          "AutomationAssumeRole":{"type":"String","default":""},
          "Ids":{"type":"StringList","minItems":1,"maxItems":2,"allowedPattern":"^i-[a-f0-9]+$"}}}"#;
        let s = parse_document_content(c).unwrap();
        let names: Vec<_> = s.parameters.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["AutomationAssumeRole", "Ids", "Zeta"]);
        assert_eq!(s.parameters[0].default.as_deref(), Some(""));
        assert_eq!(s.parameters[1].min_items, Some(1));
        assert_eq!(s.parameters[2].allowed_values, ["a", "b"]);
        assert!(parse_document_content("not json").is_err());
    }

    #[test]
    fn kinds_follow_the_declared_type() {
        assert_eq!(kind_of("X", "String"), ParamKind::String);
        assert_eq!(kind_of("InstanceId", "String"), ParamKind::InstanceId);
        assert_eq!(
            kind_of("X", "AWS::EC2::Instance::Id"),
            ParamKind::InstanceId
        );
        assert_eq!(
            kind_of("X", "List<AWS::EC2::Instance::Id>"),
            ParamKind::InstanceIdList
        );
        assert_eq!(kind_of("X", "MapList"), ParamKind::MapList);
        assert_eq!(
            kind_of("X", "List<AWS::SSM::Parameter::Name>"),
            ParamKind::StringList
        );
        assert_eq!(kind_of("X", "Whatever"), ParamKind::String);
    }

    #[test]
    fn allowed_values_and_pattern_are_checked() {
        let mut s = spec("Mode", "String");
        s.allowed_values = vec!["Scan".into(), "Install".into()];
        assert_eq!(encode_value(&s, "Scan").unwrap(), ["Scan"]);
        let e = encode_value(&s, "Delete").unwrap_err();
        assert!(e.user_message.contains("must be one of"));
        let mut p = spec("Name", "String");
        p.allowed_pattern = Some("^[a-z]{3}$".into());
        assert!(encode_value(&p, "abc").is_ok());
        assert!(encode_value(&p, "ab1").is_err());
        // A pattern the local engine cannot compile is left to AWS.
        p.allowed_pattern = Some("^(?=a)a$".into());
        assert!(encode_value(&p, "zzz").is_ok());
    }

    #[test]
    fn lists_booleans_integers_and_json_are_encoded() {
        let list = spec("L", "StringList");
        assert_eq!(
            encode_value(&list, "a\n\n b \r\nc").unwrap(),
            ["a", "b", "c"]
        );
        assert!(encode_value(&list, "\n\n").is_err());
        let b = spec("B", "Boolean");
        assert_eq!(encode_value(&b, " TRUE ").unwrap(), ["true"]);
        assert!(encode_value(&b, "yes").is_err());
        let i = spec("I", "Integer");
        assert_eq!(encode_value(&i, " 42 ").unwrap(), ["42"]);
        assert!(encode_value(&i, "4x").is_err());
        let m = spec("M", "MapList");
        assert_eq!(
            encode_value(&m, r#"[ {"Key": "a"} ]"#).unwrap(),
            [r#"[{"Key":"a"}]"#]
        );
        assert!(encode_value(&m, r#"{"Key":"a"}"#).is_err());
        assert!(encode_value(&m, "[1]").is_err());
        let sm = spec("S", "StringMap");
        assert!(encode_value(&sm, r#"{"a":["b"]}"#).is_ok());
        assert!(encode_value(&sm, "[]").is_err());
        let ids = spec("InstanceIds", "StringList");
        assert_eq!(ids.kind, ParamKind::InstanceIdList);
        assert!(encode_value(&ids, "i-0123456789abcdef0").is_ok());
        assert!(encode_value(&ids, "nope").is_err());
        let one = spec("InstanceId", "String");
        assert!(encode_value(&one, "i-0123456789abcdef0\n").is_ok());
    }

    #[test]
    fn control_characters_and_long_values_are_refused() {
        let s = spec("S", "String");
        assert!(encode_value(&s, "a\u{0}b").is_err());
        assert!(encode_value(&s, &"x".repeat(MAX_VALUE_CHARS + 1)).is_err());
        assert!(encode_value(&s, "multi\nline").is_ok());
    }

    #[test]
    fn build_uses_defaults_and_requires_the_rest() {
        let mut role = ParamSpec::basic(ASSUME_ROLE_PARAMETER, "String", "", Some(""));
        role.allowed_pattern = Some("^$|^arn:aws:iam::[0-9]{12}:role/.+$".into());
        let specs = vec![
            role,
            spec("Req", "String"),
            ParamSpec::basic("Opt", "Boolean", "", Some("false")),
        ];
        let none = build_parameters(&specs, &[]).unwrap_err();
        assert!(none.user_message.contains("Req"));
        let ok = build_parameters(&specs, &[("Req".into(), "x".into())]).unwrap();
        assert_eq!(ok.sent.keys().collect::<Vec<_>>(), ["Req"]);
        assert_eq!(ok.defaulted.len(), 2);
        let bad_role = build_parameters(
            &specs,
            &[
                ("Req".into(), "x".into()),
                (ASSUME_ROLE_PARAMETER.into(), "role".into()),
            ],
        );
        assert!(bad_role.is_err());
        assert!(build_parameters(
            &specs,
            &[("Req".into(), "x".into()), ("Nope".into(), "y".into())]
        )
        .is_err());
        assert!(build_parameters(
            &specs,
            &[("Req".into(), "x".into()), ("Req".into(), "y".into())]
        )
        .is_err());
    }

    #[test]
    fn terminal_statuses_follow_the_api_reference() {
        for s in [
            "Success",
            "Failed",
            "TimedOut",
            "Cancelled",
            "CompletedWithSuccess",
            "CompletedWithFailure",
            "Exited",
            "Rejected",
        ] {
            assert!(is_execution_terminal(s), "{s}");
        }
        for s in [
            "Pending",
            "InProgress",
            "Waiting",
            "Cancelling",
            "PendingApproval",
            "Approved",
            "Scheduled",
            "RunbookInProgress",
            "PendingChangeCalendarOverride",
            "SomethingNew",
            "",
        ] {
            assert!(!is_execution_terminal(s), "{s}");
        }
        assert_eq!(status_chip("CompletedWithFailure"), "failed");
        assert_eq!(status_chip("Success"), "ok");
        assert_eq!(status_chip("Cancelling"), "running");
        assert_eq!(status_chip("Exited"), "cancelled");
        assert_eq!(status_chip("???"), "unknown");
    }

    #[test]
    fn names_and_ids_are_validated() {
        assert!(validate_document_name("AWS-RestartEC2Instance").is_ok());
        assert!(validate_document_name("arn:aws:ssm:eu-west-1:123456789012:document/X").is_ok());
        assert!(validate_document_name("a b").is_err());
        assert!(validate_document_name("ab").is_err());
        assert!(validate_version_choice("$DEFAULT").is_ok());
        assert!(validate_version_choice("12").is_ok());
        assert!(validate_version_choice("012").is_err());
        assert!(validate_version_choice("$OTHER").is_err());
        assert!(validate_execution_id("0a1b2c3d-0000-4000-8000-0123456789ab").is_ok());
        assert!(validate_execution_id("x").is_err());
        assert_eq!(
            DocOwner::parse("SELF").unwrap().filter_value(),
            Some("Self")
        );
        assert_eq!(
            DocOwner::parse("shared").unwrap().filter_value(),
            Some("Private")
        );
        assert_eq!(DocOwner::parse("all").unwrap().filter_value(), None);
        assert!(DocOwner::parse("mine").is_err());
        assert!(DocOwner::Shared.keeps("210987654321", "123456789012"));
        assert!(!DocOwner::Shared.keeps("123456789012", "123456789012"));
        assert_eq!(
            api_document_name("Doc", "111122223333", "123456789012", "eu-west-1"),
            "arn:aws:ssm:eu-west-1:111122223333:document/Doc"
        );
        assert_eq!(
            api_document_name("Doc", "123456789012", "123456789012", "eu-west-1"),
            "Doc"
        );
        assert_eq!(
            api_document_name("AWS-X", "Amazon", "123456789012", "eu-west-1"),
            "AWS-X"
        );
    }
}
