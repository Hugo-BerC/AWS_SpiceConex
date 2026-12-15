//! aws adapter: STS, SSM and EC2 calls (fleet view: docs/aws/fleet-view-contract.md) and the two
//! session calls `StartSession` and `TerminateSession` (docs/aws/m3-start-terminate-session.md).
//! Run Command calls: docs/aws/m8-run-command.md. `SendCommand` and `CancelCommand` make one attempt too.
//! Reads retry up to 3 attempts. The session calls make exactly one attempt and are never retried.
#![forbid(unsafe_code)]
mod automation;
mod config;
mod containers;
mod databases;
mod disks;
mod dns;
mod dynamodb;
mod edge;
mod errors;
mod instance_detail;
mod metrics;
mod organizations;
mod run_command;
mod s3;
mod sdk;
mod storage;
pub use automation::AUTOMATION_ACTIONS;
pub use config::INVENTORY_ACTIONS;
pub use containers::CONTAINER_ACTIONS;
pub use databases::DATABASE_ACTIONS;
pub use disks::DISK_ACTIONS;
pub use dns::DNS_ACTIONS;
pub use dynamodb::DYNAMODB_ACTIONS;
pub use edge::EDGE_ACTIONS;
pub use errors::{classify, ErrorClass};
pub use instance_detail::INSTANCE_DETAIL_ACTIONS;
pub use metrics::METRICS_ACTIONS;
pub use organizations::ORGANIZATIONS_ACTIONS;
pub use run_command::RUN_COMMAND_ACTIONS;
pub use s3::S3_ACTIONS;
pub use sdk::{SdkAws, ACTIONS_USED};
pub use storage::STORAGE_ACTIONS;
