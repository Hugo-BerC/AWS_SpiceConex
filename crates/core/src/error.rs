//! The single application error type (docs/10-architecture.md section 3).
use crate::redact::redact;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Classification of an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    Internal,
    SignInRequired,
    CredentialError,
    Network,
    Throttled,
    AccessDenied,
    AuditUnavailable,
    ContextInvalidated,
    Cancelled,
    Validation,
    StoreError,
    Unsupported,
    PortBusy,
    LaunchFailed,
    ReadOnlyContext,
    ConfirmationInvalid,
    ExecuteModeOff,
    PlanNotFound,
    PlanExpired,
    TargetsChanged,
    NotFound,
    OutcomeUnknown,
}

/// The IAM action (and resource, when AWS names one) that AWS refused. Already redacted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeniedAction {
    pub action: String,
    pub resource: Option<String>,
}

/// Error carried across every layer. `detail_redacted` is redacted by every constructor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppError {
    pub kind: ErrorKind,
    pub user_message: String,
    pub detail_redacted: String,
    pub recoverable: bool,
}

impl AppError {
    /// Build an error. `detail` is passed through `core::redact` here.
    pub fn new(kind: ErrorKind, user_message: &str, detail: &str, recoverable: bool) -> Self {
        Self {
            kind,
            user_message: redact(user_message),
            detail_redacted: redact(detail),
            recoverable,
        }
    }

    /// Non-recoverable internal error with no detail.
    pub fn internal(user_message: &str) -> Self {
        Self::new(ErrorKind::Internal, user_message, "", false)
    }

    pub fn sign_in_required(detail: &str) -> Self {
        Self::new(ErrorKind::SignInRequired, "Sign in required", detail, true)
    }

    pub fn credential_error(user_message: &str, detail: &str) -> Self {
        Self::new(ErrorKind::CredentialError, user_message, detail, true)
    }

    pub fn network(detail: &str) -> Self {
        Self::new(ErrorKind::Network, "Network error", detail, true)
    }

    pub fn throttled(detail: &str) -> Self {
        Self::new(ErrorKind::Throttled, "Request throttled", detail, true)
    }

    /// `action` is the denied IAM action, kept in `detail_redacted` as `action=<name>`.
    pub fn access_denied(action: &str, detail: &str) -> Self {
        let text = format!("action={action}; {detail}");
        Self::new(ErrorKind::AccessDenied, "Access denied", &text, true)
    }

    /// Like `access_denied`, with the denied resource kept as `resource=<arn>`.
    pub fn access_denied_with_resource(action: &str, resource: &str, detail: &str) -> Self {
        let text = format!("action={action}; resource={resource}; {detail}");
        Self::new(ErrorKind::AccessDenied, "Access denied", &text, true)
    }

    /// The structured denied action, parsed from `detail_redacted`. `None` for other kinds or
    /// when no `action=` field exists.
    pub fn denied_action(&self) -> Option<DeniedAction> {
        if self.kind != ErrorKind::AccessDenied {
            return None;
        }
        let mut action = None;
        let mut resource = None;
        for part in self.detail_redacted.split("; ") {
            if let Some(a) = part.strip_prefix("action=") {
                action.get_or_insert_with(|| a.to_owned());
            } else if let Some(r) = part.strip_prefix("resource=") {
                resource.get_or_insert_with(|| r.to_owned());
            }
        }
        action.map(|action| DeniedAction { action, resource })
    }

    pub fn audit_unavailable(detail: &str) -> Self {
        Self::new(
            ErrorKind::AuditUnavailable,
            "Audit log unavailable",
            detail,
            false,
        )
    }

    pub fn context_invalidated(detail: &str) -> Self {
        Self::new(
            ErrorKind::ContextInvalidated,
            "Context invalidated",
            detail,
            false,
        )
    }

    pub fn cancelled() -> Self {
        Self::new(ErrorKind::Cancelled, "Cancelled", "", true)
    }

    pub fn validation(user_message: &str) -> Self {
        Self::new(ErrorKind::Validation, user_message, "", true)
    }

    pub fn store(detail: &str) -> Self {
        Self::new(ErrorKind::StoreError, "Storage error", detail, true)
    }

    /// The thing asked for belongs to an older generation or no longer exists.
    pub fn not_found(user_message: &str) -> Self {
        Self::new(ErrorKind::NotFound, user_message, "", true)
    }
    pub fn unsupported(user_message: &str) -> Self {
        Self::new(ErrorKind::Unsupported, user_message, "", true)
    }
    pub fn port_busy(port: u16) -> Self {
        Self::new(
            ErrorKind::PortBusy,
            "Local port is in use",
            &format!("port={port}"),
            true,
        )
    }
    pub fn launch_failed(detail: &str) -> Self {
        Self::new(
            ErrorKind::LaunchFailed,
            "Could not start the plugin",
            detail,
            true,
        )
    }
    pub fn read_only_context() -> Self {
        Self::new(
            ErrorKind::ReadOnlyContext,
            "This context is read-only",
            "",
            true,
        )
    }
    pub fn execute_mode_off() -> Self {
        Self::new(ErrorKind::ExecuteModeOff, "Execute mode is off", "", true)
    }
    pub fn plan_not_found() -> Self {
        Self::new(
            ErrorKind::PlanNotFound,
            "The plan does not exist or was already used",
            "",
            true,
        )
    }
    pub fn plan_expired() -> Self {
        Self::new(ErrorKind::PlanExpired, "The plan expired", "", true)
    }
    /// detail names the difference (ids only).
    pub fn targets_changed(detail: &str) -> Self {
        Self::new(
            ErrorKind::TargetsChanged,
            "The targets changed since the plan was made",
            detail,
            true,
        )
    }
    /// The send may or may not have reached AWS. Never retried by the app.
    pub fn outcome_unknown(detail: &str) -> Self {
        Self::new(
            ErrorKind::OutcomeUnknown,
            "Outcome unknown: the command may have been sent",
            detail,
            true,
        )
    }
    pub fn confirmation_invalid() -> Self {
        Self::new(
            ErrorKind::ConfirmationInvalid,
            "Confirmation is invalid or expired",
            "",
            true,
        )
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.user_message)
    }
}

impl std::error::Error for AppError {}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn display_shows_user_message_only() {
        let e = AppError::new(ErrorKind::Internal, "something failed", "detail", false);
        assert_eq!(e.to_string(), "something failed");
        assert_eq!(e.detail_redacted, "detail");
        assert!(!e.recoverable);
    }

    #[test]
    fn access_denied_keeps_action() {
        let e = AppError::access_denied("ssm:DescribeInstanceInformation", "not authorized");
        assert_eq!(e.kind, ErrorKind::AccessDenied);
        assert!(e
            .detail_redacted
            .contains("action=ssm:DescribeInstanceInformation"));
    }

    #[test]
    fn denied_action_parses_action_and_resource() {
        let e = AppError::access_denied_with_resource(
            "ssm:StartSession",
            "arn:aws:ec2:us-east-1:123456789012:instance/i-0123456789abcdef0",
            "explicit deny",
        );
        let d = e.denied_action().expect("denied");
        assert_eq!(d.action, "ssm:StartSession");
        assert_eq!(
            d.resource.as_deref(),
            Some("arn:aws:ec2:us-east-1:123456789012:instance/i-0123456789abcdef0")
        );
        let plain = AppError::access_denied("ec2:DescribeInstances", "x");
        let d = plain.denied_action().expect("denied");
        assert_eq!(d.resource, None);
        assert!(AppError::network("action=x").denied_action().is_none());
    }

    #[test]
    fn denied_resource_canary_does_not_survive() {
        let e = AppError::access_denied_with_resource(
            "ssm:StartSession",
            "arn:aws:ssm:::x/AKIAABCDEFGHIJKLMNOP",
            "AKIAABCDEFGHIJKLMNOP",
        );
        assert!(!e.detail_redacted.contains("AKIAABCDEFGHIJKLMNOP"));
        let d = e.denied_action().expect("denied");
        assert!(!d
            .resource
            .unwrap_or_default()
            .contains("AKIAABCDEFGHIJKLMNOP"));
    }

    #[test]
    fn constructor_redacts_detail() {
        let e = AppError::network("failed with AKIAABCDEFGHIJKLMNOP");
        assert!(!e.detail_redacted.contains("AKIAABCDEFGHIJKLMNOP"));
    }

    #[test]
    fn constructor_redacts_user_message() {
        let e = AppError::new(ErrorKind::Internal, "bad AKIAABCDEFGHIJKLMNOP", "", false);
        assert!(!e.user_message.contains("AKIAABCDEFGHIJKLMNOP"));
    }
    #[test]
    fn m3_kinds() {
        assert_eq!(AppError::port_busy(8080).kind, ErrorKind::PortBusy);
        assert_eq!(AppError::launch_failed("x").kind, ErrorKind::LaunchFailed);
        assert_eq!(
            AppError::read_only_context().kind,
            ErrorKind::ReadOnlyContext
        );
        assert_eq!(
            AppError::confirmation_invalid().kind,
            ErrorKind::ConfirmationInvalid
        );
    }
    #[test]
    fn kinds_and_recoverability() {
        assert_eq!(
            AppError::sign_in_required("").kind,
            ErrorKind::SignInRequired
        );
        assert_eq!(AppError::cancelled().kind, ErrorKind::Cancelled);
        assert!(!AppError::audit_unavailable("x").recoverable);
        assert!(!AppError::context_invalidated("x").recoverable);
        assert_eq!(AppError::unsupported("mfa").kind, ErrorKind::Unsupported);
        assert_eq!(AppError::validation("bad").kind, ErrorKind::Validation);
        assert_eq!(AppError::store("x").kind, ErrorKind::StoreError);
        assert_eq!(AppError::throttled("x").kind, ErrorKind::Throttled);
        assert_eq!(
            AppError::credential_error("m", "x").kind,
            ErrorKind::CredentialError
        );
    }
}
