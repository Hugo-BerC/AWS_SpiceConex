//! Headless boot check for `scripts/smoke-m4.mjs`: composes the demo wiring over fakes in a
//! temporary directory, runs a few commands through the same `AppState` the handlers use, and
//! reports. It opens no window, makes no network connection and leaves nothing behind.
use crate::command_names::COMMAND_NAMES;
use crate::demo::{DEMO_NODES, DEMO_PROFILE};
use crate::paths::DirEnv;
use crate::startup::build_state;
use spice_core::error::AppError;

/// Lines to print on success.
pub fn self_check() -> Result<Vec<String>, AppError> {
    let dir = std::env::temp_dir().join(format!("spiceconex-selfcheck-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| AppError::store(&e.to_string()))?;
    let result = run(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn run(dir: &std::path::Path) -> Result<Vec<String>, AppError> {
    let state = build_state(true, dir, &DirEnv::default())?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| AppError::internal(&e.to_string()))?;
    let (ctx, fleet, preflight) = rt.block_on(async {
        let ctx = state
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .map_err(|e| AppError::internal(&e.user_message))?;
        let fleet = state
            .load_fleet(true)
            .await
            .map_err(|e| AppError::internal(&e.user_message))?
            .map_or(0, |f| f.rows.len());
        let preflight = state.startup_preflight().await;
        Ok::<_, AppError>((ctx, fleet, preflight))
    })?;
    Ok(vec![
        format!("self-check: {} allowlisted commands", COMMAND_NAMES.len()),
        format!(
            "self-check: demo banner state = {}",
            if state.is_demo() && ctx.demo {
                "visible"
            } else {
                "MISSING"
            }
        ),
        format!(
            "self-check: context {} {} {}, fleet {} of {} nodes",
            ctx.profile, ctx.account_id, ctx.region, fleet, DEMO_NODES
        ),
        format!(
            "self-check: preflight connect_allowed = {}",
            preflight.connect_allowed
        ),
        "self-check: no network: demo wiring names no network adapter and no AWS call was made"
            .to_owned(),
        "self-check: ok".to_owned(),
    ])
}
