//! Start-up wiring: settings, directories, and the real or demo composition. Read once in `main`.
use crate::api::Api;
use crate::compose::{patterns_from_settings, wire, SystemClock};
use crate::demo::demo_runtime;
use crate::paths::{data_dir, owner_only_warning, DirEnv, Os};
use crate::state::{AppState, Backend};
use auth::{AwsCliConfig, ExportCredentialsSource};
use aws::SdkAws;
use exec::{ExecHost, ExecToolProbe, TcpPortProbe};
use spice_core::error::AppError;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use store::{FileAuditSink, FileFavouritesStore, FileSettingsStore};

/// The environment variable that turns demo mode on. Read once at start, never a command.
pub const DEMO_ENV: &str = "SPICECONEX_DEMO";

/// True when `SPICECONEX_DEMO` is `1`.
pub fn demo_requested() -> bool {
    std::env::var(DEMO_ENV).is_ok_and(|v| v == "1")
}

/// Build the state. `base` is the data directory (settings, favourites, audit, logs). Demo mode
/// keeps its own settings, favourites and audit under `base/demo`.
pub fn build_state(demo: bool, base: &Path, env: &DirEnv) -> Result<AppState, AppError> {
    let mut warnings = Vec::new();
    if let Some(w) = owner_only_warning(Os::current(), base, env) {
        warnings.push(w);
    }
    let root = if demo {
        base.join("demo")
    } else {
        base.to_path_buf()
    };
    let settings_store = FileSettingsStore::new(root.join("settings.toml"));
    let loaded = settings_store.load()?;
    if loaded.recovered_from_corrupt {
        warnings.push("The settings file was unreadable and was moved to settings.toml.bad. Defaults are in use.".to_owned());
    }
    let settings = loaded.settings;
    let patterns = patterns_from_settings(&settings);
    let favourites = FileFavouritesStore::new(root.join("favourites.toml"));
    let backend = if demo {
        let d = demo_runtime(&base.join("audit"), &root.join("audit"), patterns)?;
        Backend::Demo(Box::new(Api::new(
            d.runtime,
            settings,
            settings_store,
            favourites,
            warnings,
        )))
    } else {
        let cli = settings.aws_cli_path.as_ref().map(PathBuf::from);
        let plugin = settings.plugin_path.as_ref().map(PathBuf::from);
        let creds = ExportCredentialsSource::new(AwsCliConfig {
            program: cli.clone(),
            ..AwsCliConfig::default()
        });
        let mut host = ExecHost::new();
        if let Some(p) = &plugin {
            host = host.with_plugin_path(p.clone());
        }
        let tools = ExecToolProbe {
            aws_cli_path: cli,
            plugin_path: plugin,
            ..ExecToolProbe::default()
        };
        let sink = Arc::new(FileAuditSink::open(root.join("audit"))?);
        let rt = wire(
            Arc::new(SdkAws::new()),
            Arc::new(creds),
            sink,
            Arc::new(SystemClock),
            Arc::new(host),
            Arc::new(TcpPortProbe),
            Arc::new(tools),
            patterns,
        );
        Backend::Real(Box::new(Api::new(
            rt,
            settings,
            settings_store,
            favourites,
            warnings,
        )))
    };
    Ok(AppState::new(backend))
}

/// The data directory of this user, or an error when the environment gives no absolute base.
pub fn resolve_base() -> Result<(PathBuf, DirEnv), AppError> {
    let env = DirEnv::from_process();
    let base = data_dir(Os::current(), &env)
        .ok_or_else(|| AppError::store("Cannot determine the user data directory"))?;
    Ok((base, env))
}
