// The closed list of backend commands (docs/10 section 6). `build.rs` includes this file to
// build the Tauri app manifest, `commands.rs` registers exactly these handlers, and
// `tests/ipc_allowlist.rs` checks that the capability file grants exactly these and nothing else.
/// Every command the UI may call, in registration order.
pub const COMMAND_NAMES: [&str; 18] = [
    "list_profiles",
    "select_context",
    "sign_in",
    "load_fleet",
    "open_session",
    "open_tunnel",
    "confirm",
    "stop",
    "stop_all",
    "terminal_input",
    "terminal_resize",
    "list_favourites",
    "save_favourite",
    "delete_favourite",
    "preflight",
    "get_settings",
    "set_settings",
    "verify_audit",
];
