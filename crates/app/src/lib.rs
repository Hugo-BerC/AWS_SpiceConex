//! Composition root. Scaffold only: Tauri is added after Milestone 1.
#![forbid(unsafe_code)]

pub mod compose;
pub mod demo;
pub mod paths;

fn crate_of<T>() -> &'static str {
    std::any::type_name::<T>()
        .split("::")
        .next()
        .unwrap_or_default()
}

/// Names of the crates this root composes, taken from one real type of each adapter.
pub fn composed_crates() -> [&'static str; 4] {
    [
        crate_of::<aws::SdkAws>(),
        crate_of::<auth::ExportCredentialsSource>(),
        crate_of::<store::FileAuditSink>(),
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
