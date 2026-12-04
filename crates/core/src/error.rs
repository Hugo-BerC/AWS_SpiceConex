//! The single application error type (docs/10-architecture.md section 3).
use std::fmt;

/// Classification of an error. More kinds are added with the services that raise them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Internal,
}

/// Error carried across every layer. `detail_redacted` must already be redacted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppError {
    pub kind: ErrorKind,
    pub user_message: String,
    pub detail_redacted: String,
    pub recoverable: bool,
}

impl AppError {
    /// Non-recoverable internal error with no detail.
    pub fn internal(user_message: &str) -> Self {
        Self {
            kind: ErrorKind::Internal,
            user_message: user_message.to_owned(),
            detail_redacted: String::new(),
            recoverable: false,
        }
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
        let mut e = AppError::internal("something failed");
        e.detail_redacted = "detail".to_owned();
        assert_eq!(e.to_string(), "something failed");
        assert_eq!(e.kind, ErrorKind::Internal);
        assert!(!e.recoverable);
    }
}
