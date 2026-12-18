//! The Tauri application: manages the state, registers the closed command list, runs the poll
//! loop that turns registry changes and terminal bytes into events, and guards window close.
use crate::commands;
use crate::state::AppState;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager, WindowEvent};

/// Terminal output is forwarded this often, so a typed key echoes within a frame.
const TERMINAL_TICK: Duration = Duration::from_millis(8);
/// The state work (exits, kill deadlines, tunnels, run list, warnings) runs every this many ticks
/// (about 100 ms).
const STATE_EVERY: u32 = 12;

/// Start the window. Returns when the application exits.
pub fn run(state: AppState) -> Result<(), tauri::Error> {
    let state = Arc::new(state);
    let poll_state = state.clone();
    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let handle = app.handle().clone();
            let st = poll_state.clone();
            tauri::async_runtime::spawn(async move {
                // The first call runs the version probes and closes the connect gate if needed.
                st.startup_preflight().await;
                let mut interval = tokio::time::interval(TERMINAL_TICK);
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let mut n: u32 = 0;
                loop {
                    interval.tick().await;
                    n = n.wrapping_add(1);
                    if !n.is_multiple_of(STATE_EVERY) {
                        for t in st.terminal_tick() {
                            let _ = handle.emit("terminal_data", t);
                        }
                        continue;
                    }
                    let tick = st.tick().await;
                    for t in tick.terminal {
                        let _ = handle.emit("terminal_data", t);
                    }
                    if let Some(runs) = tick.runs {
                        let _ = handle.emit("run_state_changed", runs);
                    }
                    for w in tick.warnings {
                        let _ = handle.emit("warning", w);
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<Arc<AppState>>();
                let running = state.running();
                if !running.is_empty() {
                    api.prevent_close();
                    let _ = window.emit("quit_requested", running);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_profiles,
            commands::select_context,
            commands::sign_in,
            commands::load_fleet,
            commands::open_session,
            commands::open_tunnel,
            commands::confirm,
            commands::stop,
            commands::stop_all,
            commands::test_tunnel,
            commands::open_tunnel_in_browser,
            commands::terminal_input,
            commands::terminal_resize,
            commands::list_favourites,
            commands::save_favourite,
            commands::delete_favourite,
            commands::preflight,
            commands::get_settings,
            commands::set_settings,
            commands::verify_audit,
            commands::get_audit_status,
            commands::archive_audit_log,
            commands::execute_mode_status,
            commands::set_execute_mode,
            commands::plan_command,
            commands::execute_plan,
            commands::poll_command,
            commands::get_invocation_output,
            commands::cancel_command,
            commands::find_command,
            commands::plan_connectivity_check,
            commands::get_connectivity_result,
            commands::list_command_history,
            commands::get_command_history,
            commands::get_command_history_output,
            commands::diagnose_node,
            commands::list_volumes,
            commands::get_volume_sizing,
            commands::create_dashboard,
            commands::delete_dashboard,
            commands::import_disk_csv,
            commands::list_databases,
            commands::list_storage,
            commands::get_storage_detail,
            commands::list_dns_zones,
            commands::get_dns_zone_detail,
            commands::list_dns_regional,
            commands::list_ecs_clusters,
            commands::list_ecs_services,
            commands::list_ecs_tasks,
            commands::list_eks_clusters,
            commands::get_eks_detail,
            commands::inventory_select_context,
            commands::inventory_list_aggregators,
            commands::inventory_counts,
            commands::inventory_run,
            commands::inventory_more,
            commands::inventory_activate,
            commands::inventory_view,
            commands::inventory_get_item,
            commands::automation_list_documents,
            commands::automation_describe_document,
            commands::automation_plan,
            commands::automation_execute,
            commands::automation_poll,
            commands::automation_list_executions,
            commands::automation_stop,
            commands::profile_region,
            commands::get_diagnostics,
            commands::read_log,
            commands::config_discover,
            commands::config_preview,
            commands::config_write,
            commands::config_cancel,
            commands::get_instance_detail,
            commands::get_instance_recommendations,
            commands::preview_dashboard,
            commands::list_cloudfront_distributions,
            commands::list_acm_certificates,
            commands::get_acm_certificate,
            commands::set_collapsed_groups,
            commands::plan_patch_baseline,
            commands::log_picker,
            commands::get_metrics,
            commands::list_ebs_volumes,
            commands::create_volume_dashboard,
            commands::list_dynamodb_tables,
            commands::get_dynamodb_table,
            commands::list_s3_buckets,
            commands::get_s3_bucket,
            commands::command_list_documents,
            commands::command_describe_document,
            commands::plan_document,
            commands::preview_volume_dashboard,
        ])
        .run(tauri::generate_context!())
}
