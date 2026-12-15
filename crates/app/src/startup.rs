//! Start-up wiring: settings, directories, and the real or demo composition. Read once in `main`.
use crate::api::Api;
use crate::compose::{patterns_from_settings, wire, SystemClock};
use crate::config_api::ConfigApi;
use crate::demo::demo_runtime;
use crate::demo_config::DemoConfigFile;
use crate::paths::{data_dir, owner_only_warning, DirEnv, Os};
use crate::state::{AppState, Backend, ConfigBackend};
use auth::{AwsCliConfig, CliConfigFile, ExportCredentialsSource};
use aws::SdkAws;
use exec::{ExecHost, ExecToolProbe, TcpPortProbe};
use spice_core::error::AppError;
use spice_core::fakes::FakeOrganizations;
use spice_core::services::config_setup::ConfigSetupService;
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
    let (backend, config) = if demo {
        let d = demo_runtime(&base.join("audit"), &root.join("audit"), patterns)?;
        let demo_file = Arc::new(DemoConfigFile::temp());
        let config = ConfigBackend::Demo(Box::new(ConfigApi::new(ConfigSetupService::new(
            Arc::new(FakeOrganizations::demo()),
            demo_file.clone(),
            demo_file,
            d.runtime.audit.clone(),
            Arc::new(SystemClock),
        ))));
        let api = Backend::Demo(Box::new(Api::new(
            d.runtime,
            settings,
            settings_store,
            favourites,
            warnings,
        )));
        (api, config)
    } else {
        let cli = settings.aws_cli_path.as_ref().map(PathBuf::from);
        let plugin = settings.plugin_path.as_ref().map(PathBuf::from);
        let cli_config = AwsCliConfig {
            program: cli.clone(),
            ..AwsCliConfig::default()
        };
        let creds = ExportCredentialsSource::new(cli_config.clone());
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
        let config = ConfigBackend::Real(Box::new(ConfigApi::new(ConfigSetupService::new(
            Arc::new(SdkAws::new()),
            Arc::new(ExportCredentialsSource::new(cli_config.clone())),
            Arc::new(CliConfigFile::new(cli_config)),
            rt.audit.clone(),
            Arc::new(SystemClock),
        ))));
        let api = Backend::Real(Box::new(Api::new(
            rt,
            settings,
            settings_store,
            favourites,
            warnings,
        )));
        (api, config)
    };
    Ok(AppState::new(backend).with_config(config))
}

/// The data directory of this user, or an error when the environment gives no absolute base.
pub fn resolve_base() -> Result<(PathBuf, DirEnv), AppError> {
    let env = DirEnv::from_process();
    let base = data_dir(Os::current(), &env)
        .ok_or_else(|| AppError::store("Cannot determine the user data directory"))?;
    Ok((base, env))
}
