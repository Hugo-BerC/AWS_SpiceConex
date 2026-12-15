//! Application services, generic over the ports (no `dyn`).
pub mod audit;
pub mod automation;
pub mod config_setup;
pub mod containers;
pub mod context;
pub mod databases;
pub mod disks;
pub mod dns;
pub mod dynamodb;
pub mod edge;
pub mod fleet;
pub mod instance_detail;
pub mod inventory;
pub mod metrics;
pub mod preflight;
pub mod remote_exec;
pub mod runs;
pub mod s3;
pub mod session;
pub mod storage;
pub mod tunnel;

#[cfg(all(test, feature = "fakes"))]
mod automation_tests;
#[cfg(all(test, feature = "fakes"))]
mod config_setup_tests;
#[cfg(all(test, feature = "fakes"))]
mod inventory_tests;
#[cfg(all(test, feature = "fakes"))]
mod remote_exec_tests;
#[cfg(all(test, feature = "fakes"))]
mod run_tests;
#[cfg(all(test, feature = "fakes"))]
mod tests;
