//! Run Command domain (docs/11 section 6, ADR-0014): documents and effect classes as data,
//! plans, limits, execute-mode timing, status classification and poll schedule. No I/O.
//!
//! There is no confirmation type here. The review screen and the single Execute press are the
//! only gate (owner decision D2); every other control of docs/11 section 6 stays.
use super::connectivity::PresetPlan;
use super::context::{Context, Generation};
use super::node::Node;
use super::readiness::Readiness;
use crate::error::AppError;
use crate::redact::redact;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use time::{Duration, OffsetDateTime};

/// Execute mode lasts this long (docs/11 section 6.1).
pub const MODE_TTL: Duration = Duration::minutes(15);
/// Execute mode in a production context.
pub const MODE_TTL_PRODUCTION: Duration = Duration::minutes(5);
/// A plan is void this long after creation (docs/11 section 6.3).
pub const PLAN_TTL: Duration = Duration::minutes(5);
/// Plans kept per context. The oldest is dropped at the sixth.
pub const MAX_PLANS: usize = 5;
pub const MAX_TARGETS: usize = 50;
pub const MAX_SCRIPT_LINES: usize = 100;
/// Design constant, not an AWS limit (the document limit is 64 KB).
pub const MAX_SCRIPT_BYTES: usize = 32 * 1024;
pub const DEFAULT_MAX_CONCURRENCY: u32 = 5;
pub const MAX_CONCURRENCY: u32 = 50;
/// Production ceiling. There is no override (typed overrides were removed by D2).
pub const MAX_CONCURRENCY_PRODUCTION: u32 = 10;
pub const DEFAULT_MAX_ERRORS: u32 = 0;
pub const DEFAULT_TIMEOUT_SECONDS: u32 = 600;
pub const MIN_TIMEOUT_SECONDS: u32 = 30;
pub const MAX_TIMEOUT_SECONDS: u32 = 2_592_000;
/// `GetCommandInvocation` returns at most this many characters of stdout.
pub const STDOUT_LIMIT: usize = 24_000;
/// `GetCommandInvocation` returns at most this many characters of stderr.
pub const STDERR_LIMIT: usize = 8_000;
/// `InvocationDoesNotExist` inside this window after send is "not visible yet".
pub const NOT_VISIBLE_WINDOW: Duration = Duration::seconds(30);
/// Margin subtracted from the send time in "find command" (clock skew).
pub const FIND_SKEW: Duration = Duration::seconds(60);
pub const FIND_MAX_PAGES: usize = 5;
/// Invocation pages read per poll.
pub const POLL_MAX_INVOCATION_PAGES: usize = 5;
/// Marker the adapter puts in the detail of the `InvocationDoesNotExist` error.
pub const INVOCATION_DOES_NOT_EXIST: &str = "InvocationDoesNotExist";
pub const COMMENT_PREFIX: &str = "spiceconex:";
pub const CANCEL_TEXT: &str =
    "Cancel is a request. AWS gives no guarantee that the command or process stops.";
pub const DELIVERY_TIMEOUT_TEXT: &str =
    "Delivery timeout: the command does not start if it is not delivered within this time.";
pub const CLOUDTRAIL_NOTE: &str =
    "The script is sent to AWS and can appear in CloudTrail request data.";

// ---------------------------------------------------------------- documents as data

/// How much damage a document can do (docs/11 section 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentClass {
    ReadOnly,
    ArbitraryCode,
    Mutating,
    Unknown,
}

/// The documents the app can plan, by fixed key. Never a free name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKey {
    Shell,
    PowerShell,
    PatchBaseline,
    /// Any Run Command document chosen from the list (ADR-0014 amendment 2). Never parsed from
    /// the UI.
    Custom,
}

impl DocumentKey {
    /// Only `shell` and `powershell` parse. Document names, empty and long strings do not.
    pub fn parse(s: &str) -> Result<Self, AppError> {
        match s {
            "shell" => Ok(Self::Shell),
            "powershell" => Ok(Self::PowerShell),
            "patch_baseline" => Ok(Self::PatchBaseline),
            _ => Err(AppError::validation("Unknown document key")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::PowerShell => "powershell",
            Self::PatchBaseline => "patch_baseline",
            Self::Custom => "custom",
        }
    }
}

/// One row of `data/document-classes.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentRow {
    pub key: String,
    pub name: String,
    pub class: DocumentClass,
    pub platform_family: String,
    pub parameter: String,
}

const DOCUMENT_DATA: &str = include_str!("../../data/document-classes.toml");

/// Parse the data file: `[[document]]` tables with `key = "value"` lines. Rows with a missing
/// field are dropped, so a broken file shows up as a failing row-count test.
pub fn parse_document_rows(text: &str) -> Vec<DocumentRow> {
    let mut rows = Vec::new();
    let mut cur: Option<BTreeMap<String, String>> = None;
    let mut flush = |cur: &mut Option<BTreeMap<String, String>>| {
        if let Some(m) = cur.take() {
            let get = |k: &str| m.get(k).cloned();
            if let (Some(key), Some(name), Some(class), Some(platform_family), Some(parameter)) = (
                get("key"),
                get("name"),
                get("class"),
                get("platform_family"),
                get("parameter"),
            ) {
                let class = match class.as_str() {
                    "read_only" => DocumentClass::ReadOnly,
                    "arbitrary_code" => DocumentClass::ArbitraryCode,
                    "mutating" => DocumentClass::Mutating,
                    _ => DocumentClass::Unknown,
                };
                rows.push(DocumentRow {
                    key,
                    name,
                    class,
                    platform_family,
                    parameter,
                });
            }
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[document]]" {
            flush(&mut cur);
            cur = Some(BTreeMap::new());
        } else if let (Some(m), Some((k, v))) = (cur.as_mut(), line.split_once('=')) {
            let v = v.trim();
            if let Some(v) = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                m.insert(k.trim().to_owned(), v.to_owned());
            }
        }
    }
    flush(&mut cur);
    rows
}

/// The reviewed allow-list.
pub fn document_rows() -> &'static [DocumentRow] {
    static ROWS: OnceLock<Vec<DocumentRow>> = OnceLock::new();
    ROWS.get_or_init(|| parse_document_rows(DOCUMENT_DATA))
}

/// The row for a fixed key.
pub fn document_row(key: DocumentKey) -> Option<&'static DocumentRow> {
    document_rows().iter().find(|r| r.key == key.as_str())
}

/// Effect class of a document name. Anything not in the data file is `Unknown`. The class is
/// never inferred from the name.
pub fn class_of_document(name: &str) -> DocumentClass {
    document_rows()
        .iter()
        .find(|r| r.name == name)
        .map_or(DocumentClass::Unknown, |r| r.class)
}

/// Parameters of `AWS-RunPatchBaseline` as the form sends them (ADR-0014 amendment).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchParams {
    pub install: bool,
    pub reboot_if_needed: bool,
    pub install_override_list: Option<String>,
    pub baseline_override: Option<String>,
}
const MAX_PATCH_OVERRIDE: usize = 16 * 1024;
impl PatchParams {
    /// `operation` is `Scan` or `Install`, `reboot_option` is `RebootIfNeeded` or `NoReboot`.
    /// The two override texts are optional, at most 16 KiB, without control characters other
    /// than tab and line breaks. Empty text counts as not given.
    pub fn new(
        operation: &str,
        reboot_option: &str,
        install_override_list: Option<&str>,
        baseline_override: Option<&str>,
    ) -> Result<Self, AppError> {
        let install = match operation {
            "Scan" => false,
            "Install" => true,
            _ => return Err(AppError::validation("Operation must be Scan or Install")),
        };
        let reboot_if_needed = match reboot_option {
            "RebootIfNeeded" => true,
            "NoReboot" => false,
            _ => {
                return Err(AppError::validation(
                    "Reboot option must be RebootIfNeeded or NoReboot",
                ))
            }
        };
        let clean = |t: Option<&str>, what: &str| -> Result<Option<String>, AppError> {
            let Some(t) = t.map(str::trim).filter(|t| !t.is_empty()) else {
                return Ok(None);
            };
            if t.len() > MAX_PATCH_OVERRIDE || has_bad_control(t) {
                return Err(AppError::validation(&format!(
                    "{what} is too long or has a control character"
                )));
            }
            Ok(Some(t.to_owned()))
        };
        Ok(Self {
            install,
            reboot_if_needed,
            install_override_list: clean(install_override_list, "The install override list")?,
            baseline_override: clean(baseline_override, "The baseline override")?,
        })
    }
    /// The `Parameters` map of `SendCommand`.
    pub fn parameters(&self) -> BTreeMap<String, Vec<String>> {
        let mut m = BTreeMap::from([
            (
                "Operation".to_owned(),
                vec![if self.install { "Install" } else { "Scan" }.to_owned()],
            ),
            (
                "RebootOption".to_owned(),
                vec![if self.reboot_if_needed {
                    "RebootIfNeeded"
                } else {
                    "NoReboot"
                }
                .to_owned()],
            ),
        ]);
        if let Some(t) = &self.install_override_list {
            m.insert("InstallOverrideList".to_owned(), vec![t.clone()]);
        }
        if let Some(t) = &self.baseline_override {
            m.insert("BaselineOverride".to_owned(), vec![t.clone()]);
        }
        m
    }
    /// Scan only reports (read-only effect). Install changes the node and may reboot it.
    pub fn class(&self) -> DocumentClass {
        if self.install {
            DocumentClass::Mutating
        } else {
            DocumentClass::ReadOnly
        }
    }
}

fn has_bad_control(s: &str) -> bool {
    s.chars()
        .any(|c| c.is_control() && c != '\t' && c != '\n' && c != '\r')
}

/// Split and validate script text: 1 to 100 lines, at most 32 KiB, no control characters other
/// than tab, LF and CR.
pub fn validate_commands(text: &str) -> Result<Vec<String>, AppError> {
    if text.len() > MAX_SCRIPT_BYTES {
        return Err(AppError::validation("The script is larger than 32 KiB"));
    }
    if has_bad_control(text) {
        return Err(AppError::validation(
            "The script contains a control character",
        ));
    }
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if lines.is_empty() || lines.iter().all(|l| l.trim().is_empty()) {
        return Err(AppError::validation("The script is empty"));
    }
    if lines.len() > MAX_SCRIPT_LINES {
        return Err(AppError::validation("The script has more than 100 lines"));
    }
    Ok(lines)
}

/// `^(i-(\w{8}|\w{17})|mi-\w{17})$`, deduplicated in order, 1 to 50 entries.
pub fn validate_exec_targets(ids: &[String]) -> Result<Vec<String>, AppError> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        super::validate::validate_node_id(id)?;
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    if out.is_empty() || out.len() > MAX_TARGETS {
        return Err(AppError::validation("Select between 1 and 50 nodes"));
    }
    Ok(out)
}

/// Concurrency, error and delivery-timeout limits as absolute numbers (no percentages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ExecLimits {
    pub max_concurrency: u32,
    pub max_errors: u32,
    pub timeout_seconds: u32,
}

impl ExecLimits {
    /// Validate for a context and a target count. Production caps concurrency at 10, no override.
    pub fn new(
        max_concurrency: u32,
        max_errors: u32,
        timeout_seconds: u32,
        production: bool,
        target_count: usize,
    ) -> Result<Self, AppError> {
        let ceiling = if production {
            MAX_CONCURRENCY_PRODUCTION
        } else {
            MAX_CONCURRENCY
        };
        if max_concurrency == 0 || max_concurrency > ceiling {
            return Err(AppError::validation(if production {
                "Concurrency must be between 1 and 10 in a production context"
            } else {
                "Concurrency must be between 1 and 50"
            }));
        }
        if usize::try_from(max_errors).map_or(true, |e| e > target_count) {
            return Err(AppError::validation(
                "Max errors cannot exceed the number of targets",
            ));
        }
        if !(MIN_TIMEOUT_SECONDS..=MAX_TIMEOUT_SECONDS).contains(&timeout_seconds) {
            return Err(AppError::validation(
                "Delivery timeout must be between 30 and 2592000 seconds",
            ));
        }
        Ok(Self {
            max_concurrency,
            max_errors,
            timeout_seconds,
        })
    }
}

// ---------------------------------------------------------------- targets

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExcludeReason {
    NotManaged,
    NotOnline,
    PlatformMismatch,
    /// A preset targets one platform family and the node is of another.
    PresetPlatform,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanTarget {
    pub id: String,
    pub name: Option<String>,
    pub platform: String,
    /// Always `Online`: other nodes are excluded.
    pub ping_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExcludedTarget {
    pub id: String,
    pub reason: ExcludeReason,
}

/// Decide whether a fleet row can run the document. Used at plan time and again before send.
pub fn classify_target(
    node: &Node,
    platform_types: &[String],
) -> Result<PlanTarget, ExcludeReason> {
    if !node.managed {
        return Err(ExcludeReason::NotManaged);
    }
    if node.readiness != Readiness::Ready {
        return Err(ExcludeReason::NotOnline);
    }
    let platform = node
        .platform
        .as_deref()
        .filter(|p| platform_types.iter().any(|t| t.eq_ignore_ascii_case(p)))
        .ok_or(ExcludeReason::PlatformMismatch)?;
    Ok(PlanTarget {
        id: node.id.clone(),
        name: node.name.clone(),
        platform: platform.to_owned(),
        ping_status: "Online".to_owned(),
    })
}

// ---------------------------------------------------------------- plan

/// UUID-shaped plan id. `comment()` is the marker used to find the command after an unknown send.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct PlanId(String);

impl PlanId {
    /// Build from 32 hex characters (random bits from the service).
    pub fn from_hex32(hex: &str) -> Result<Self, AppError> {
        if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(AppError::internal("Invalid plan id source"));
        }
        let h = hex.to_ascii_lowercase();
        Ok(Self(format!(
            "{}-{}-4{}-8{}-{}",
            &h[0..8],
            &h[8..12],
            &h[13..16],
            &h[17..20],
            &h[20..32]
        )))
    }

    /// Parse the text form received from the UI.
    pub fn parse(s: &str) -> Result<Self, AppError> {
        let b = s.as_bytes();
        let ok = b.len() == 36
            && b.iter().enumerate().all(|(i, c)| match i {
                8 | 13 | 18 | 23 => *c == b'-',
                _ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
            });
        if ok {
            Ok(Self(s.to_owned()))
        } else {
            Err(AppError::validation("Invalid plan id"))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `spiceconex:` plus the first 8 hex characters of the id (19 characters).
    pub fn comment(&self) -> String {
        format!("{COMMENT_PREFIX}{}", &self.0[0..8])
    }
}

/// The immutable plan stored by the backend. `execute_plan` takes only its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub id: PlanId,
    pub created: OffsetDateTime,
    pub expires: OffsetDateTime,
    pub generation: Generation,
    pub context: Context,
    pub document_key: DocumentKey,
    pub document_name: String,
    pub document_owner: String,
    /// Numeric version resolved at plan time. Never `$LATEST` or `$DEFAULT`.
    pub document_version: String,
    pub document_hash: String,
    pub document_hash_type: String,
    pub platform_types: Vec<String>,
    pub class: DocumentClass,
    pub parameters: BTreeMap<String, Vec<String>>,
    pub targets: Vec<PlanTarget>,
    pub excluded: Vec<ExcludedTarget>,
    pub limits: ExecLimits,
    /// Set when the plan was made by a fixed-script preset (ADR-0015).
    pub preset: Option<PresetPlan>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of the canonical parameters (sorted names, length-prefixed values).
pub fn parameters_sha256(params: &BTreeMap<String, Vec<String>>) -> String {
    let mut h = Sha256::new();
    for (k, vs) in params {
        h.update(k.len().to_string().as_bytes());
        h.update(b":");
        h.update(k.as_bytes());
        h.update(vs.len().to_string().as_bytes());
        h.update(b"[");
        for v in vs {
            h.update(v.len().to_string().as_bytes());
            h.update(b":");
            h.update(v.as_bytes());
        }
        h.update(b"]");
    }
    hex(&h.finalize())
}

impl Plan {
    pub fn comment(&self) -> String {
        self.id.comment()
    }

    pub fn target_ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.targets.iter().map(|t| t.id.clone()).collect();
        v.sort_unstable();
        v
    }

    pub fn parameters_sha256(&self) -> String {
        parameters_sha256(&self.parameters)
    }

    /// SHA-256 of everything that is sent: document, version, hash, targets, parameters,
    /// comment and limits.
    pub fn plan_hash(&self) -> String {
        let mut h = Sha256::new();
        for part in [
            self.document_name.as_str(),
            self.document_version.as_str(),
            self.document_hash.as_str(),
            self.document_hash_type.as_str(),
            &self.comment(),
            &self.parameters_sha256(),
            &self.target_ids().join(","),
            &format!(
                "{}/{}/{}",
                self.limits.max_concurrency, self.limits.max_errors, self.limits.timeout_seconds
            ),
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

    /// Display model for the review screen. Text that holds a secret shape is redacted and the
    /// parameter is flagged, so the screen is honest that it differs from what is sent.
    pub fn view(&self, now: OffsetDateTime) -> PlanView {
        let parameters = self
            .parameters
            .iter()
            .map(|(name, values)| {
                // A preset command is built by the app from the fixed script and one base64
                // line. The redactor would mask that line as a secret shape, and the review must
                // show what is sent, so the text of a preset plan is shown as it is.
                let shown: Vec<String> = if self.preset.is_some() {
                    values.clone()
                } else {
                    values.iter().map(|v| redact(v)).collect()
                };
                ParamView {
                    name: name.clone(),
                    redacted: &shown != values,
                    values: shown,
                }
            })
            .collect();
        PlanView {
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
            document_hash_type: self.document_hash_type.clone(),
            platform_types: self
                .platform_types
                .iter()
                .map(|p| crate::redact::redact_name(p))
                .collect(),
            effect_class: self.class,
            parameters,
            targets: self
                .targets
                .iter()
                .map(|t| PlanTarget {
                    name: t.name.as_deref().map(crate::redact::redact_name),
                    ..t.clone()
                })
                .collect(),
            excluded: self.excluded.clone(),
            limits: self.limits,
            comment: self.comment(),
            expires_in_seconds: (self.expires - now).whole_seconds().max(0),
            delivery_timeout_text: DELIVERY_TIMEOUT_TEXT.to_owned(),
            cancel_text: CANCEL_TEXT.to_owned(),
            cloudtrail_note: CLOUDTRAIL_NOTE.to_owned(),
            preset: self.preset.as_ref().map(|p| PresetView {
                id: p.id.to_owned(),
                script_sha256: p.script_sha256.clone(),
                // Decoded from the literal command text, not from the validated rows: the review
                // shows what the node will decode.
                rows: self
                    .parameters
                    .get("commands")
                    .and_then(|c| super::connectivity::rows_from_command(c))
                    .unwrap_or_default(),
            }),
        }
    }
}

/// Preset fields of the review: id, pinned script hash and the decoded rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PresetView {
    pub id: String,
    pub script_sha256: String,
    pub rows: Vec<(String, u16)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParamView {
    pub name: String,
    pub values: Vec<String>,
    /// True when a value held a secret shape and is shown masked.
    pub redacted: bool,
}

/// Everything the review screen shows (docs/11 section 6.2). No secret type is reachable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanView {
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
    pub effect_class: DocumentClass,
    pub parameters: Vec<ParamView>,
    pub targets: Vec<PlanTarget>,
    pub excluded: Vec<ExcludedTarget>,
    pub limits: ExecLimits,
    pub comment: String,
    pub expires_in_seconds: i64,
    pub delivery_timeout_text: String,
    pub cancel_text: String,
    pub cloudtrail_note: String,
    pub preset: Option<PresetView>,
}

// ---------------------------------------------------------------- execute mode

/// Execute mode of the current context. Never persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ModeStatus {
    Off,
    On { seconds_left: i64 },
}

/// Lifetime of execute mode for a context.
pub fn mode_ttl(production: bool) -> Duration {
    if production {
        MODE_TTL_PRODUCTION
    } else {
        MODE_TTL
    }
}

// ---------------------------------------------------------------- statuses

/// State of one node's invocation. Unknown strings are `Other` and non-terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InvocationState {
    Pending,
    InProgress,
    Delayed,
    NotVisibleYet,
    Success,
    Failed,
    Cancelled,
    TimedOut,
    DeliveryTimedOut,
    Undeliverable,
    Terminated,
    Other(String),
}

impl InvocationState {
    pub fn is_terminal(&self) -> bool {
        !matches!(
            self,
            Self::Pending | Self::InProgress | Self::Delayed | Self::NotVisibleYet | Self::Other(_)
        )
    }
}

/// Lower case, without spaces, underscores or hyphens ("Delivery Timed Out" is "deliverytimedout").
pub fn normalise_status(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

fn state_of(norm: &str) -> Option<InvocationState> {
    Some(match norm {
        "pending" => InvocationState::Pending,
        "inprogress" => InvocationState::InProgress,
        "delayed" => InvocationState::Delayed,
        "success" => InvocationState::Success,
        "failed" => InvocationState::Failed,
        "cancelled" => InvocationState::Cancelled,
        "timedout" | "executiontimedout" => InvocationState::TimedOut,
        "deliverytimedout" => InvocationState::DeliveryTimedOut,
        "undeliverable" => InvocationState::Undeliverable,
        "terminated" => InvocationState::Terminated,
        _ => return None,
    })
}

/// Classify on `StatusDetails` first, then `Status`. Strings are shown verbatim elsewhere.
pub fn classify_invocation(status: &str, details: &str) -> InvocationState {
    state_of(&normalise_status(details))
        .or_else(|| state_of(&normalise_status(status)))
        .unwrap_or_else(|| {
            let shown = if details.trim().is_empty() {
                status
            } else {
                details
            };
            InvocationState::Other(redact(shown))
        })
}

/// Command-level terminal check (docs/aws/m8-run-command.md section 7.4). `Cancelling`, `Delayed`,
/// `Pending`, `In Progress` and every unknown string are non-terminal.
pub fn is_command_terminal(status: &str, details: &str) -> bool {
    const DETAILS: [&str; 7] = [
        "success",
        "deliverytimedout",
        "executiontimedout",
        "failed",
        "incomplete",
        "cancelled",
        "rateexceeded",
    ];
    const STATUS: [&str; 4] = ["success", "failed", "cancelled", "timedout"];
    DETAILS.contains(&normalise_status(details).as_str())
        || STATUS.contains(&normalise_status(status).as_str())
}

/// Seconds to wait before the next poll after `done` polls (3, 3, 5, 8, 12, then 15). Never
/// below 3, which is the floor per command.
pub fn poll_delay_seconds(done: u32) -> i64 {
    match done {
        0 | 1 => 3,
        2 => 5,
        3 => 8,
        4 => 12,
        _ => 15,
    }
}

/// Lifecycle of one executed plan (docs/10 design section 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Sending,
    Sent,
    Monitoring,
    CancelRequested,
    Finished,
    OutcomeUnknown,
    MonitoringStopped,
    MonitorError,
}

/// Cut to `limit` characters. The flag is true when the text reached the limit.
pub fn cut_chars(s: &str, limit: usize) -> (String, bool) {
    let n = s.chars().count();
    (s.chars().take(limit).collect(), n >= limit)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn data_file_has_exactly_the_three_reviewed_rows() {
        let rows = document_rows();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "AWS-RunShellScript");
        assert_eq!(rows[1].name, "AWS-RunPowerShellScript");
        assert_eq!(rows[2].name, "AWS-RunPatchBaseline");
        assert!(rows[..2]
            .iter()
            .all(|r| r.class == DocumentClass::ArbitraryCode && r.parameter == "commands"));
        assert_eq!(rows[2].class, DocumentClass::Mutating);
        assert_eq!(rows[2].parameter, "Operation");
    }
    #[test]
    fn patch_params_are_validated_and_scan_is_read_only() {
        let scan = PatchParams::new("Scan", "NoReboot", None, Some("  ")).unwrap();
        assert_eq!(scan.class(), DocumentClass::ReadOnly);
        assert_eq!(scan.parameters().len(), 2);
        let install =
            PatchParams::new("Install", "RebootIfNeeded", Some("s3://b/list.txt"), None).unwrap();
        assert_eq!(install.class(), DocumentClass::Mutating);
        assert_eq!(install.parameters()["RebootOption"], vec!["RebootIfNeeded"]);
        assert_eq!(install.parameters()["InstallOverrideList"].len(), 1);
        assert!(PatchParams::new("scan", "NoReboot", None, None).is_err());
        assert!(PatchParams::new("Scan", "Reboot", None, None).is_err());
        assert!(PatchParams::new("Scan", "NoReboot", Some("a\u{7}b"), None).is_err());
        let long = "x".repeat(20_000);
        assert!(PatchParams::new("Scan", "NoReboot", None, Some(&long)).is_err());
        assert_eq!(
            DocumentKey::parse("patch_baseline").unwrap(),
            DocumentKey::PatchBaseline
        );
    }
    #[test]
    fn class_comes_from_data_not_from_the_name() {
        assert_eq!(
            class_of_document("AWS-RunShellScript"),
            DocumentClass::ArbitraryCode
        );
        assert_eq!(
            class_of_document("AWS-ReadOnlyInventory"),
            DocumentClass::Unknown
        );
        assert_eq!(class_of_document("ReadOnly"), DocumentClass::Unknown);
    }

    #[test]
    fn broken_rows_are_dropped() {
        let rows = parse_document_rows("[[document]]\nkey = \"x\"\n");
        assert!(rows.is_empty());
    }

    #[test]
    fn document_key_accepts_only_fixed_keys() {
        assert_eq!(DocumentKey::parse("shell").unwrap(), DocumentKey::Shell);
        assert_eq!(
            DocumentKey::parse("powershell").unwrap(),
            DocumentKey::PowerShell
        );
        for bad in ["AWS-RunShellScript", "", &"a".repeat(129), "Shell"] {
            assert!(DocumentKey::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn commands_bounds() {
        assert!(validate_commands("").is_err());
        assert!(validate_commands("  \n ").is_err());
        assert_eq!(validate_commands("echo a\necho b\n").unwrap().len(), 2);
        let hundred = vec!["x"; 100].join("\n");
        assert!(validate_commands(&hundred).is_ok());
        let over = vec!["x"; 101].join("\n");
        assert!(validate_commands(&over).is_err());
        assert!(validate_commands(&"a".repeat(MAX_SCRIPT_BYTES)).is_ok());
        assert!(validate_commands(&"a".repeat(MAX_SCRIPT_BYTES + 1)).is_err());
        assert!(validate_commands("a\0b").is_err());
        assert!(validate_commands("a\u{1b}[31m").is_err());
        assert!(validate_commands("a\tb\r\nc").is_ok());
    }

    #[test]
    fn targets_bounds_and_dedup() {
        let id = |n: usize| format!("i-{n:017x}");
        let ids = |n: usize| (0..n).map(id).collect::<Vec<_>>();
        assert!(validate_exec_targets(&[]).is_err());
        assert_eq!(validate_exec_targets(&ids(1)).unwrap().len(), 1);
        assert_eq!(validate_exec_targets(&ids(50)).unwrap().len(), 50);
        assert!(validate_exec_targets(&ids(51)).is_err());
        let dup = vec![id(1), id(1)];
        assert_eq!(validate_exec_targets(&dup).unwrap().len(), 1);
        assert!(validate_exec_targets(&["x".to_owned()]).is_err());
    }

    #[test]
    fn limits_table() {
        // (concurrency, errors, timeout, production, targets, ok)
        let rows = [
            (5, 0, 600, false, 3, true),
            (1, 3, 30, false, 3, true),
            (50, 0, 2_592_000, false, 3, true),
            (10, 0, 600, true, 3, true),
            (0, 0, 600, false, 3, false),
            (51, 0, 600, false, 3, false),
            (11, 0, 600, true, 3, false),
            (5, 4, 600, false, 3, false),
            (5, 0, 29, false, 3, false),
            (5, 0, 2_592_001, false, 3, false),
        ];
        for (c, e, t, p, n, ok) in rows {
            assert_eq!(
                ExecLimits::new(c, e, t, p, n).is_ok(),
                ok,
                "{c} {e} {t} {p}"
            );
        }
    }

    #[test]
    fn mode_ttl_by_context() {
        assert_eq!(mode_ttl(false), Duration::seconds(900));
        assert_eq!(mode_ttl(true), Duration::seconds(300));
    }

    #[test]
    fn plan_id_shape_and_comment() {
        let id = PlanId::from_hex32("0123456789abcdef0123456789abcdef").unwrap();
        assert_eq!(id.as_str().len(), 36);
        assert!(PlanId::parse(id.as_str()).is_ok());
        let c = id.comment();
        assert_eq!(c.len(), 19);
        assert!(c.starts_with("spiceconex:"));
        assert!(c[11..].bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(PlanId::from_hex32("short").is_err());
        assert!(PlanId::parse("not-a-uuid").is_err());
        assert!(PlanId::parse(&id.as_str().to_uppercase()).is_err());
    }

    #[test]
    fn status_table() {
        // (status, details, terminal command, terminal invocation)
        let rows = [
            ("Success", "Success", true, true),
            ("Failed", "Failed", true, true),
            ("Failed", "Delivery Timed Out", true, true),
            ("TimedOut", "Execution Timed Out", true, true),
            ("Cancelled", "Cancelled", true, true),
            ("Success", "Incomplete", true, true),
            ("Failed", "Rate Exceeded", true, true),
            ("Pending", "Pending", false, false),
            ("InProgress", "In Progress", false, false),
            ("InProgress", "Delayed", false, false),
            ("Cancelling", "Cancelling", false, false),
            ("Cancelling", "", false, false),
            ("Weird", "Something New", false, false),
            ("", "", false, false),
            ("Failed", "Undeliverable", true, true),
            ("Failed", "Terminated", true, true),
            ("pending", "DELIVERY  TIMED OUT", true, true),
        ];
        for (status, details, cmd, inv) in rows {
            assert_eq!(
                is_command_terminal(status, details),
                cmd,
                "{status}/{details}"
            );
            assert_eq!(
                classify_invocation(status, details).is_terminal(),
                inv,
                "{status}/{details}"
            );
        }
    }

    #[test]
    fn other_state_holds_redacted_text() {
        let s = classify_invocation("X", "AKIAABCDEFGHIJKLMNOP");
        match s {
            InvocationState::Other(t) => assert!(!t.contains("AKIAABCDEFGHIJKLMNOP")),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn poll_delays_grow_and_never_drop_below_three() {
        let d: Vec<i64> = (0..8).map(poll_delay_seconds).collect();
        assert_eq!(d, [3, 3, 5, 8, 12, 15, 15, 15]);
        assert!((0..100).all(|n| poll_delay_seconds(n) >= 3));
    }

    #[test]
    fn cut_reports_the_limit() {
        assert_eq!(cut_chars("abc", 5), ("abc".to_owned(), false));
        assert_eq!(cut_chars("abcde", 5), ("abcde".to_owned(), true));
        assert_eq!(cut_chars("abcdef", 5), ("abcde".to_owned(), true));
    }

    #[test]
    fn parameters_hash_is_stable_and_order_independent() {
        let mut a = BTreeMap::new();
        a.insert("commands".to_owned(), vec!["echo 1".to_owned()]);
        a.insert("workingDirectory".to_owned(), vec!["/tmp".to_owned()]);
        let mut b = BTreeMap::new();
        b.insert("workingDirectory".to_owned(), vec!["/tmp".to_owned()]);
        b.insert("commands".to_owned(), vec!["echo 1".to_owned()]);
        assert_eq!(parameters_sha256(&a), parameters_sha256(&b));
        b.insert("commands".to_owned(), vec!["echo 2".to_owned()]);
        assert_ne!(parameters_sha256(&a), parameters_sha256(&b));
        assert_eq!(parameters_sha256(&a).len(), 64);
    }
}
