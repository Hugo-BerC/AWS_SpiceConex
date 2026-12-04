//! store adapter. Scaffold only: no behaviour yet.
#![forbid(unsafe_code)]

/// Name of this crate, used by the scaffold smoke test.
pub const CRATE_NAME: &str = "store";

/// Error returned by every entry point until the adapter is implemented.
pub fn not_implemented() -> core::error::AppError {
    core::error::AppError::internal("not implemented")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_links_core() {
        assert_eq!(CRATE_NAME, "store");
        let e = not_implemented();
        assert!(!e.recoverable);
    }
}
