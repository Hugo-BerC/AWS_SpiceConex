//! Process and PTY execution adapter: `ProcessHost` over the Session Manager plugin, the plugin
//! argument adapter (one module), the plugin output parser and the local port probe.
#![forbid(unsafe_code)]
pub mod host;
pub mod plugin;
pub mod plugin_output;
pub mod probe;
pub mod pty;
pub mod tool_probe;
pub use host::ExecHost;
pub use probe::TcpPortProbe;
pub use tool_probe::ExecToolProbe;
/// Name of this crate, used by the scaffold smoke test.
pub const CRATE_NAME: &str = "exec";
