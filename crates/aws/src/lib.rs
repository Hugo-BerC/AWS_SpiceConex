//! aws adapter: read-only STS, SSM and EC2 calls for the fleet view (docs/aws/fleet-view-contract.md).
//! No `StartSession` or `TerminateSession` exists in this milestone.
#![forbid(unsafe_code)]

mod errors;
mod sdk;

pub use errors::{classify, ErrorClass};
pub use sdk::{SdkAws, ACTIONS_USED};
