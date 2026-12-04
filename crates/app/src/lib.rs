//! Composition root. Scaffold only: Tauri is added after Milestone 1.
#![forbid(unsafe_code)]

/// Names of the crates this root composes.
pub fn composed_crates() -> [&'static str; 4] {
    [
        aws::CRATE_NAME,
        auth::CRATE_NAME,
        store::CRATE_NAME,
        exec::CRATE_NAME,
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn composes_all_adapters() {
        assert_eq!(super::composed_crates(), ["aws", "auth", "store", "exec"]);
    }
}
