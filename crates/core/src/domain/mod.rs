//! Domain types. No I/O, no adapters.
pub mod audit;
pub mod automation;
pub mod config_gen;
pub mod confirm;
pub mod connectivity;
#[cfg(test)]
mod connectivity_tests;
pub mod container;
pub mod context;
pub mod database;
pub mod diagnose;
#[cfg(test)]
mod diagnose_tests;
pub mod disk;
pub mod disk_perf;
pub mod dns;
pub mod dynamodb;
pub mod ebs_sizing;
pub mod edge;
pub mod fleet;
pub mod fleet_inputs;
pub mod instance_detail;
pub mod inventory;
pub mod metrics;
pub mod node;
pub mod patterns;
pub mod preflight;
pub mod readiness;
pub mod region;
pub mod remote_exec;
pub mod s3;
pub mod session;
pub mod storage;
pub mod tunnel;
pub mod validate;
