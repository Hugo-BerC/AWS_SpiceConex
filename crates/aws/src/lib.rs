//! aws adapter: STS, SSM and EC2 calls (fleet view: docs/aws/fleet-view-contract.md) and the two
//! session calls `StartSession` and `TerminateSession` (docs/aws/m3-start-terminate-session.md).
//! Reads retry up to 3 attempts. The session calls make exactly one attempt and are never retried.
#![forbid(unsafe_code)]
mod errors;
mod sdk;
pub use errors::{classify, ErrorClass};
pub use sdk::{SdkAws, ACTIONS_USED};
