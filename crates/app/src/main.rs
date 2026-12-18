//! SpiceConex desktop entry point. `--self-check` boots the demo wiring without a window and
//! prints what it found (used by `scripts/smoke-m4.mjs`). `SPICECONEX_DEMO=1` starts the window
//! in demo mode.
#![forbid(unsafe_code)]
use app::selfcheck::self_check;
use app::startup::{acquire_instance_lock, build_state, demo_requested, resolve_base};
use std::io::Write;

fn main() {
    let mut out = std::io::stdout();
    if std::env::args().any(|a| a == "--self-check") {
        match self_check() {
            Ok(lines) => {
                for l in lines {
                    let _ = writeln!(out, "{l}");
                }
            }
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "self-check failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let result = resolve_base()
        .and_then(|(base, env)| {
            // One instance per user (and per mode): two processes must never share the audit chain.
            let lock = if demo_requested() {
                None
            } else {
                Some(acquire_instance_lock(&base)?)
            };
            let state = build_state(demo_requested(), &base, &env)?;
            Ok((state, lock))
        })
        // The detail carries the useful sentence (for example: already running).
        .map_err(|e| format!("{}: {}", e.user_message, e.detail_redacted))
        .and_then(|(state, _lock)| app::shell::run(state).map_err(|e| e.to_string()));
    if let Err(e) = result {
        let _ = writeln!(std::io::stderr(), "SpiceConex could not start: {e}");
        std::process::exit(1);
    }
}
