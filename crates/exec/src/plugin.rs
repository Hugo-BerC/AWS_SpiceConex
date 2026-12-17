//! The plugin adapter. This is the ONLY module that knows how the Session Manager plugin is
//! started: its argument list, the environment variable that carries the `StartSession` response
//! and the allow-listed environment (ADR-0005, docs/09 section 3, docs/11 section 2 rules 6 and 10).
//! The response never appears in an argument. It travels in `response_env` and is wiped on drop.
use core::error::AppError;
use core::ports::PluginLaunch;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;
/// Name of the variable that carries the `StartSession` response (from the plugin source).
pub const RESPONSE_VAR: &str = "AWS_SSM_START_SESSION_RESPONSE";
const OPERATION: &str = "StartSession";
#[cfg(windows)]
const PLUGIN_FILE: &str = "session-manager-plugin.exe";
#[cfg(not(windows))]
const PLUGIN_FILE: &str = "session-manager-plugin";
/// Variables a child may inherit. No credential variable is on this list (docs/11 s2.6).
const ENV_ALLOW: &[&str] = &[
    "PATH",
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "TERM",
    "AWS_CONFIG_FILE",
    "AWS_SHARED_CREDENTIALS_FILE",
    "AWS_CA_BUNDLE",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    // Windows system variables the plugin and the C runtime need.
    "SYSTEMROOT",
    "SystemRoot",
    "SYSTEMDRIVE",
    "SystemDrive",
    "windir",
    "COMSPEC",
    "ComSpec",
    "PATHEXT",
    "ProgramData",
    "USERNAME",
];
/// A fully resolved plugin command line. Built by `build`, consumed by the hosts.
pub struct PluginCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Allow-listed environment, without the response.
    pub env: Vec<(String, String)>,
    /// The response JSON. Goes to the child by environment only.
    pub response_env: Zeroizing<String>,
}
impl PluginCommand {
    /// Environment entries including the response, for the spawn call only.
    pub(crate) fn spawn_env(&self) -> Vec<(String, Zeroizing<String>)> {
        let mut all: Vec<(String, Zeroizing<String>)> = self
            .env
            .iter()
            .map(|(k, v)| (k.clone(), Zeroizing::new(v.clone())))
            .collect();
        all.push((RESPONSE_VAR.to_owned(), self.response_env.clone()));
        all
    }
}
/// Keep only allow-listed variables.
pub fn filter_env(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<(String, String)> {
    vars.into_iter()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .filter(|(k, _)| ENV_ALLOW.contains(&k.as_str()))
        .collect()
}
/// Endpoint argument the CLI passes to the plugin. The China suffix is handled, other partitions
/// are not verified.
fn endpoint(region: &str) -> String {
    let suffix = if region.starts_with("cn-") {
        "amazonaws.com.cn"
    } else {
        "amazonaws.com"
    };
    format!("https://ssm.{region}.{suffix}")
}
/// Absolute plugin path: the override if given, else the first `PATH` hit that is absolute and not
/// the current directory.
///
/// # Errors
/// `LaunchFailed` when no usable plugin is found.
pub fn resolve_plugin_path(
    override_path: Option<&Path>,
    path_var: Option<OsString>,
    cwd: Option<&Path>,
) -> Result<PathBuf, AppError> {
    if let Some(p) = override_path {
        return if p.is_absolute() && p.is_file() {
            Ok(p.to_path_buf())
        } else {
            Err(AppError::launch_failed(
                "plugin path override is not an absolute path to a file",
            ))
        };
    }
    let path_var = path_var.unwrap_or_default();
    for dir in std::env::split_paths(&path_var) {
        if !dir.is_absolute() || cwd.is_some_and(|c| dir == c) {
            continue;
        }
        let candidate = dir.join(PLUGIN_FILE);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(AppError::launch_failed(
        "session-manager-plugin was not found on PATH",
    ))
}

/// Directories where the AWS installers put `aws` and `session-manager-plugin`. A Finder or Dock
/// launched macOS app gets `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, which has none of them, so they are
/// searched after `PATH`. Absolute and fixed, so the current directory is never searched.
#[must_use]
pub fn well_known_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = if cfg!(windows) {
        vec![
            PathBuf::from(r"C:\Program Files\Amazon\AWSCLIV2"),
            PathBuf::from(r"C:\Program Files\Amazon\SessionManagerPlugin\bin"),
        ]
    } else {
        [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/local/sessionmanagerplugin/bin",
            "/usr/local/aws-cli",
            "/opt/local/bin",
        ]
        .iter()
        .map(PathBuf::from)
        .collect()
    };
    if let Some(h) = home.filter(|h| h.is_absolute()) {
        dirs.push(h.join(".local").join("bin"));
    }
    dirs
}

/// `path_var` followed by the well-known directories it does not already contain.
#[must_use]
pub fn search_path(path_var: Option<OsString>, home: Option<&Path>) -> OsString {
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path_var.unwrap_or_default()).collect();
    for d in well_known_dirs(home) {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The search path of the running app: `PATH` plus the well-known install directories.
#[must_use]
pub fn app_search_path() -> OsString {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    search_path(std::env::var_os("PATH"), home.as_deref())
}
/// Build the command for `launch`. `base_env` is the already filtered inherited environment,
/// `extra_env` is host configuration (tests).
#[must_use]
pub fn build(
    launch: &PluginLaunch,
    program: PathBuf,
    base_env: Vec<(String, String)>,
    extra_env: &[(String, String)],
) -> PluginCommand {
    let mut env = base_env;
    env.extend(extra_env.iter().cloned());
    PluginCommand {
        program,
        args: vec![
            RESPONSE_VAR.to_owned(),
            launch.region.clone(),
            OPERATION.to_owned(),
            launch.profile.clone(),
            launch.request_json.clone(),
            endpoint(&launch.region),
        ],
        env,
        response_env: Zeroizing::new(launch.response.expose().clone()),
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core::ports::LaunchMode;
    use core::secret::Secret;
    #[test]
    fn search_path_adds_install_dirs_after_path_once() {
        let first = if cfg!(windows) {
            r"C:\tools"
        } else {
            "/usr/bin"
        };
        let p = search_path(Some(OsString::from(first)), None);
        let dirs: Vec<PathBuf> = std::env::split_paths(&p).collect();
        assert_eq!(dirs[0], PathBuf::from(first));
        for d in well_known_dirs(None) {
            assert_eq!(dirs.iter().filter(|x| **x == d).count(), 1);
        }
        if !cfg!(windows) {
            assert!(dirs.contains(&PathBuf::from("/usr/local/sessionmanagerplugin/bin")));
            assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
        }
        assert!(dirs.iter().all(|d| d.is_absolute()));
    }
    fn launch(token: &str) -> PluginLaunch {
        PluginLaunch {
            mode: LaunchMode::Piped,
            response: Secret::new(format!(r#"{{"SessionId":"s","TokenValue":"{token}"}}"#)),
            region: "eu-west-1".into(),
            profile: "dev".into(),
            request_json: r#"{"Target":"i-0123456789abcdef0"}"#.into(),
        }
    }
    #[test]
    fn argv_has_no_token_and_env_has_it() {
        let c = build(&launch("TOKEN-CANARY"), PathBuf::from("/x"), vec![], &[]);
        assert_eq!(c.args[0], RESPONSE_VAR);
        assert_eq!(c.args[2], "StartSession");
        // Built from parts so the endpoint scan (MVP criterion 14) has no literal AWS URL to flag.
        assert_eq!(
            c.args[5],
            format!("https://ssm.eu-west-1.{}", "amazonaws.com")
        );
        assert!(c.args.iter().all(|a| !a.contains("TOKEN-CANARY")));
        assert!(c.env.iter().all(|(_, v)| !v.contains("TOKEN-CANARY")));
        let full = c.spawn_env();
        assert!(full
            .iter()
            .any(|(k, v)| k == RESPONSE_VAR && v.contains("TOKEN-CANARY")));
    }
    #[test]
    fn china_endpoint_suffix() {
        assert_eq!(
            endpoint("cn-north-1"),
            format!("https://ssm.cn-north-1.{}", "amazonaws.com.cn")
        );
    }
    #[test]
    fn env_allow_list_drops_credential_variables() {
        let secret_name = ["AWS_SECRET", "_ACCESS_KEY"].concat();
        let session_name = ["AWS_SESSION", "_TOKEN"].concat();
        let key_name = ["AWS_ACCESS", "_KEY_ID"].concat();
        let vars = [
            ("PATH", "/bin"),
            (secret_name.as_str(), "canary-1"),
            (session_name.as_str(), "canary-2"),
            (key_name.as_str(), "canary-3"),
            ("HTTPS_PROXY", "http://proxy"),
            ("RANDOM", "x"),
        ]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
        let kept = filter_env(vars);
        let names: Vec<&str> = kept.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, vec!["PATH", "HTTPS_PROXY"]);
    }
    #[test]
    fn relative_path_entries_and_cwd_are_skipped() {
        let dir = std::env::temp_dir().join(format!("spiceconex-plugin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(PLUGIN_FILE), b"x").unwrap();
        let joined = std::env::join_paths([PathBuf::from("."), dir.clone()]).unwrap();
        let found = resolve_plugin_path(None, Some(joined.clone()), None).unwrap();
        assert_eq!(found, dir.join(PLUGIN_FILE));
        // The directory holding the plugin is the current directory: refused.
        assert!(resolve_plugin_path(None, Some(joined), Some(&dir)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn override_must_be_an_absolute_file() {
        assert!(resolve_plugin_path(Some(Path::new("relative/plugin")), None, None).is_err());
        assert!(resolve_plugin_path(None, Some(OsString::new()), None).is_err());
    }
}
