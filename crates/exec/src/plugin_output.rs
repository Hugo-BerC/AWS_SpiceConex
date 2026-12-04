//! Parsing of the plugin's port-forward output.

/// Line printed by the plugin when a port-forward session accepts connections (spike S4).
pub const WAITING_LINE: &str = "Waiting for connections";

#[must_use]
pub fn is_waiting_line(line: &str) -> bool {
    line.contains(WAITING_LINE)
}
