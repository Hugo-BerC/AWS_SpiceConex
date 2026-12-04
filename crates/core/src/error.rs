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
