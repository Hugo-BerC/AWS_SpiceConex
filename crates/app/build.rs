//! Tauri build step. The app manifest lists every command, so the capability file must grant each
//! one by name (`allow-<command>`): a command that is registered but not listed is not callable.
include!("src/command_names.rs");

fn main() {
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(&COMMAND_NAMES));
    if let Err(e) = tauri_build::try_build(attributes) {
        panic!("tauri build failed: {e}");
    }
}
