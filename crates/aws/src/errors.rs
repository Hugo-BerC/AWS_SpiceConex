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
                ErrorClass::AccessDenied => AppError::access_denied(action, &detail),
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
#[cfg(test)]
mod tests {
    use super::*;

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
