//! The `Context` object (ADR-0008).
use super::region::{ProfileName, Region};
use serde::Serialize;

/// Monotonic counter bumped on every context change. Results from an older generation are dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Generation(pub u64);

impl Generation {
    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Display and decision data for the selected account and region. Holds no credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Context {
    pub profile: ProfileName,
    pub region: Region,
    pub account_id: String,
    pub principal_arn: String,
    pub generation: Generation,
    pub production: bool,
    pub read_only: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_increments() {
        assert_eq!(Generation(0).next(), Generation(1));
        assert!(Generation(2) > Generation(1));
    }
}
