//! Process and PTY execution adapter. Spike stage: PTY host, port probe, plugin output parser.

pub mod plugin_output;
pub mod probe;
pub mod pty;

/// Name of this crate, used by the scaffold smoke test.
pub const CRATE_NAME: &str = "exec";
