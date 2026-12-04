//! SpiceConex desktop entry point. `--self-check` boots the demo wiring without a window and
//! prints what it found (used by `scripts/smoke-m4.mjs`). `SPICECONEX_DEMO=1` starts the window
//! in demo mode.
#![forbid(unsafe_code)]
use app::selfcheck::self_check;
use app::startup::{build_state, demo_requested, resolve_base};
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
        .and_then(|(base, env)| build_state(demo_requested(), &base, &env))
        .map_err(|e| e.to_string())
        .and_then(|state| app::shell::run(state).map_err(|e| e.to_string()));
    if let Err(e) = result {
        let _ = writeln!(std::io::stderr(), "SpiceConex could not start: {e}");
        std::process::exit(1);
    }
}
