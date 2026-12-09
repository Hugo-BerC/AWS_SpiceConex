//! Mapping of SDK errors to `AppError`. Every text goes through `core::redact` in the constructors.
use aws_smithy_types::error::display::DisplayErrorContext;
use aws_smithy_types::error::metadata::ProvideErrorMetadata;
use core::error::{AppError, ErrorKind};
use std::error::Error;
use std::fmt::Debug;

/// Coarse class of a service error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    AccessDenied,
    Throttled,
    ExpiredCredentials,
    Other,
}

/// Classify an AWS error code (`None` when the response had no code).
pub fn classify(code: Option<&str>) -> ErrorClass {
    match code {
        Some("AccessDenied" | "AccessDeniedException" | "UnauthorizedOperation") => {
            ErrorClass::AccessDenied
        }
        Some(
            "Throttling"
            | "ThrottlingException"
            | "RequestLimitExceeded"
            | "TooManyRequestsException",
        ) => ErrorClass::Throttled,
        Some(
            "ExpiredToken"
            | "ExpiredTokenException"
            | "InvalidClientTokenId"
            | "UnrecognizedClientException",
        ) => ErrorClass::ExpiredCredentials,
        _ => ErrorClass::Other,
    }
}

/// Map an SDK error. `action` is the IAM action the call needs, kept for `AccessDenied`.
pub(crate) fn map_sdk_error<E, R>(
    action: &str,
    err: &aws_smithy_runtime_api::client::result::SdkError<E, R>,
) -> AppError
where
    E: Error + ProvideErrorMetadata + Send + Sync + 'static,
    R: Debug,
{
    use aws_smithy_runtime_api::client::result::SdkError;
    let detail = DisplayErrorContext(err).to_string();
    match err {
        SdkError::ServiceError(_) | SdkError::ResponseError(_) => {
            match classify(ProvideErrorMetadata::code(err)) {
                ErrorClass::AccessDenied => denied(action, &detail),
                ErrorClass::Throttled => AppError::throttled(&detail),
                ErrorClass::ExpiredCredentials => {
                    AppError::credential_error("AWS credentials are expired or invalid", &detail)
                }
                ErrorClass::Other if matches!(err, SdkError::ResponseError(_)) => {
                    AppError::network(&detail)
                }
                ErrorClass::Other => {
                    AppError::new(ErrorKind::Internal, "AWS request failed", &detail, true)
                }
            }
        }
        SdkError::TimeoutError(_) | SdkError::DispatchFailure(_) => AppError::network(&detail),
        _ => AppError::new(ErrorKind::Internal, "AWS request failed", &detail, true),
    }
}

/// Build the AccessDenied error from the service message. The action and resource come from the
/// message when it has the usual `is not authorized to perform: <action> on resource: <arn>`
/// form. Otherwise the caller's `fallback_action` is kept and no resource is recorded. The EC2
/// "Encoded authorization failure message" blob is dropped. Never panics.
pub(crate) fn denied(fallback_action: &str, detail: &str) -> AppError {
    let detail = strip_encoded_message(detail);
    let action = word_after(detail, "perform:")
        .or_else(|| word_after(detail, "perform "))
        .filter(|a| is_action_name(a))
        .unwrap_or(fallback_action);
    match word_after(detail, "on resource:").filter(|r| is_resource_text(r)) {
        Some(resource) => AppError::access_denied_with_resource(action, resource, detail),
        None => AppError::access_denied(action, detail),
    }
}

fn strip_encoded_message(detail: &str) -> &str {
    match detail.find("Encoded authorization failure message") {
        Some(i) => detail[..i].trim_end(),
        None => detail,
    }
}

/// The whitespace-delimited word that follows `marker`, with trailing punctuation removed.
fn word_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let rest = text[text.find(marker)? + marker.len()..].trim_start();
    let word = rest.split_whitespace().next()?;
    let word = word.trim_end_matches(['.', ',', ';', ')']);
    (!word.is_empty()).then_some(word)
}

/// `service:Action`, as IAM spells it.
fn is_action_name(s: &str) -> bool {
    match s.split_once(':') {
        Some((svc, act)) => {
            !svc.is_empty()
                && !act.is_empty()
                && svc.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && act.chars().all(|c| c.is_ascii_alphanumeric() || c == '*')
        }
        None => false,
    }
}

fn is_resource_text(s: &str) -> bool {
    s.len() <= 512 && !s.contains(';') && !s.chars().any(char::is_control)
}

/// Map a session-call error: the codes the contract names (docs/aws/m3-start-terminate-session.md
/// s6) first, everything else through `map_sdk_error`.
pub(crate) fn map_session_error<E, R>(
    action: &str,
    err: &aws_smithy_runtime_api::client::result::SdkError<E, R>,
) -> AppError
where
    E: Error + ProvideErrorMetadata + Send + Sync + 'static,
    R: Debug,
{
    let code = match err {
        aws_smithy_runtime_api::client::result::SdkError::ServiceError(_) => {
            ProvideErrorMetadata::code(err)
        }
        _ => None,
    };
    let detail = |c: &str| format!("code={c} {}", DisplayErrorContext(err));
    match code {
        Some("TargetNotConnected") => AppError::new(
            ErrorKind::Validation,
            "The node is not connected to Session Manager",
            &detail("TargetNotConnected"),
            true,
        ),
        Some("InvalidDocument") => AppError::new(
            ErrorKind::Unsupported,
            "The session document is not available in this account or Region",
            &detail("InvalidDocument"),
            true,
        ),
        Some("InternalServerError") => AppError::new(
            ErrorKind::Internal,
            "AWS reported an internal error",
            &detail("InternalServerError"),
            true,
        ),
        _ => map_sdk_error(action, err),
    }
}
/// Map a Run Command error with the codes of docs/aws/m8-run-command.md s9. Everything else goes
/// through `map_sdk_error`. A network or timeout error on `SendCommand` stays `Network`: the
/// outcome is ambiguous and the service never retries it.
pub(crate) fn map_run_error<E, R>(
    action: &str,
    err: &aws_smithy_runtime_api::client::result::SdkError<E, R>,
) -> AppError
where
    E: Error + ProvideErrorMetadata + Send + Sync + 'static,
    R: Debug,
{
    let code = match err {
        aws_smithy_runtime_api::client::result::SdkError::ServiceError(_) => {
            ProvideErrorMetadata::code(err)
        }
        _ => None,
    };
    let Some(code) = code else {
        return map_sdk_error(action, err);
    };
    let detail = format!("code={code} {}", DisplayErrorContext(err));
    let (kind, message, recoverable) = match code {
        "InvalidDocument" => (
            ErrorKind::Unsupported,
            "The document is not available in this account or Region",
            true,
        ),
        "InvalidDocumentVersion" => (
            ErrorKind::Validation,
            "The document version no longer exists",
            true,
        ),
        "InvalidInstanceId" => (
            ErrorKind::Validation,
            "A target is not a valid managed node",
            true,
        ),
        "InvalidParameters" => (
            ErrorKind::Validation,
            "Parameters do not match the document",
            true,
        ),
        "UnsupportedPlatformType" => (
            ErrorKind::Validation,
            "The document does not support the platform of a target",
            true,
        ),
        "MaxDocumentSizeExceeded" => (
            ErrorKind::Validation,
            "The document is too large (64 KB limit)",
            true,
        ),
        "DuplicateInstanceId" => (ErrorKind::Validation, "A target was listed twice", true),
        "InvalidNotificationConfig"
        | "InvalidOutputFolder"
        | "InvalidRole"
        | "InvalidFilterKey" => (ErrorKind::Internal, "Unexpected request error", false),
        "InvalidNextToken" => (ErrorKind::Internal, "Unexpected request error", true),
        "InvalidCommandId" => (ErrorKind::Validation, "Unknown command ID", true),
        "InvocationDoesNotExist" => (
            ErrorKind::Validation,
            "No invocation for this node yet",
            true,
        ),
        "InvalidPluginName" => (ErrorKind::Validation, "Unknown step name", true),
        "InternalServerError" => (ErrorKind::Internal, "AWS reported an internal error", true),
        _ => return map_sdk_error(action, err),
    };
    AppError::new(kind, message, &detail, recoverable)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn denied_parses_usual_message() {
        let e = denied(
            "ssm:StartSession",
            "User: arn:aws:sts::123456789012:assumed-role/Dev/alice is not authorized to perform: ssm:StartSession on resource: arn:aws:ec2:us-east-1:123456789012:instance/i-0123456789abcdef0 because no identity-based policy allows the ssm:StartSession action",
        );
        let d = e.denied_action().unwrap();
        assert_eq!(d.action, "ssm:StartSession");
        assert_eq!(
            d.resource.as_deref(),
            Some("arn:aws:ec2:us-east-1:123456789012:instance/i-0123456789abcdef0")
        );
    }

    #[test]
    fn denied_drops_encoded_message_and_keeps_action() {
        let e = denied(
            "ec2:DescribeInstances",
            "You are not authorized to perform this operation. User: arn:aws:sts::123456789012:assumed-role/Dev/alice is not authorized to perform: ec2:DescribeInstances because no identity-based policy allows it. Encoded authorization failure message: AbCdEfGh",
        );
        let d = e.denied_action().unwrap();
        assert_eq!(d.action, "ec2:DescribeInstances");
        assert_eq!(d.resource, None);
        assert!(!e.detail_redacted.contains("AbCdEfGh"));
    }

    #[test]
    fn denied_unknown_format_falls_back_without_panic() {
        for text in [
            "",
            "nope",
            "perform:",
            "perform: not an action",
            "on resource:",
        ] {
            let e = denied("ssm:DescribeInstanceInformation", text);
            let d = e.denied_action().unwrap();
            assert_eq!(d.action, "ssm:DescribeInstanceInformation");
            assert_eq!(d.resource, None);
        }
    }

    #[test]
    fn denied_canary_in_message_is_redacted() {
        let e = denied(
            "ssm:StartSession",
            "User: x is not authorized to perform: ssm:StartSession on resource: arn:aws:ssm:::AKIAABCDEFGHIJKLMNOP",
        );
        assert!(!e.detail_redacted.contains("AKIAABCDEFGHIJKLMNOP"));
    }

    #[test]
    fn classifies_codes() {
        assert_eq!(
            classify(Some("AccessDeniedException")),
            ErrorClass::AccessDenied
        );
        assert_eq!(
            classify(Some("UnauthorizedOperation")),
            ErrorClass::AccessDenied
        );
        assert_eq!(classify(Some("ThrottlingException")), ErrorClass::Throttled);
        assert_eq!(
            classify(Some("ExpiredToken")),
            ErrorClass::ExpiredCredentials
        );
        assert_eq!(classify(Some("Whatever")), ErrorClass::Other);
        assert_eq!(classify(None), ErrorClass::Other);
    }
}
