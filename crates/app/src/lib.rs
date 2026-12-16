//! Composition root and the Tauri 2 shell (docs/10 sections 2 and 6). The logic of every command
//! lives in `api` and is tested without a window. `commands` and `shell` are the thin Tauri layer.
#![forbid(unsafe_code)]
pub mod api;
pub mod automation_dto;
pub mod command_names;
pub mod commands;
pub mod compose;
pub mod config_api;
pub mod config_dto;
pub mod connectivity_dto;
pub mod container_dto;
pub mod data_store_dto;
pub mod database_dto;
pub mod demo;
pub mod demo_config;
pub mod disk_dto;
pub mod dns_dto;
pub mod dto;
pub mod edge_dto;
pub mod exec_dto;
pub mod history_dto;
pub mod instance_dto;
pub mod inventory_dto;
pub mod metrics_dto;
pub mod paths;
pub mod selfcheck;
pub mod shell;
pub mod startup;
pub mod state;
pub mod storage_dto;
pub mod tunnel_test;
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
