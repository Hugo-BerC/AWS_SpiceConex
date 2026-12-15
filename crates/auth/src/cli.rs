//! How the AWS CLI is located and started: explicit path, argument vectors, cleaned environment.
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

/// Environment variables a CLI child may inherit (docs/11 section 2, rule 6). Compared case-insensitively.
const ALLOWED_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "PATHEXT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "USERNAME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "AWS_CONFIG_FILE",
    "AWS_SHARED_CREDENTIALS_FILE",
    "AWS_CA_BUNDLE",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
];

/// Keep only allow-listed variables.
pub fn allowed_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(k, _)| {
            let k = k.to_string_lossy().to_ascii_uppercase();
            ALLOWED_ENV.contains(&k.as_str())
        })
        .collect()
}

/// Find the `aws` executable in a `PATH`-style value. Empty and relative entries are skipped, so the
/// current directory is never searched. On Windows the name is `aws.exe` (plain `aws` does not resolve).
pub fn find_in_path(path_var: &OsString) -> Option<PathBuf> {
    let file = format!("aws{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(path_var)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

/// The config file the AWS CLI would read: `AWS_CONFIG_FILE` when set and not empty (a leading `~`
/// is the home directory), else `<home>/.aws/config`. Home is `HOME` (macOS and Linux) or, on
/// Windows, `USERPROFILE`, then `HOME`, then `HOMEDRIVE` plus `HOMEPATH`. Empty values count as unset.
/// `get` reads the environment, so tests pass fixed values.
pub(crate) fn resolve_config_path(
    get: impl Fn(&str) -> Option<OsString>,
    windows: bool,
) -> Option<PathBuf> {
    let get = |k: &str| get(k).filter(|v| !v.is_empty());
    let home = || -> Option<PathBuf> {
        let order: &[&str] = if windows {
            &["USERPROFILE", "HOME"]
        } else {
            &["HOME"]
        };
        if let Some(h) = order.iter().find_map(|k| get(k)) {
            return Some(PathBuf::from(h));
        }
        if windows {
            let mut p = get("HOMEDRIVE")?;
            p.push(get("HOMEPATH")?);
            return Some(PathBuf::from(p));
        }
        None
    };
    if let Some(file) = get("AWS_CONFIG_FILE") {
        let text = file.to_string_lossy();
        if text == "~" || text.starts_with("~/") || (windows && text.starts_with("~\\")) {
            if let Some(h) = home() {
                return Some(h.join(text[1..].trim_start_matches(['/', '\\'])));
            }
        }
        return Some(PathBuf::from(file));
    }
    Some(home()?.join(".aws").join("config"))
}

/// Settings of the AWS CLI adapter.
#[derive(Debug, Clone)]
pub struct AwsCliConfig {
    /// Explicit CLI path (a setting). When `None` the CLI is searched in `PATH`.
    pub program: Option<PathBuf>,
    /// Arguments placed before the CLI arguments. Empty in production; tests use it to run a stub.
    pub leading_args: Vec<String>,
    /// `AWS_CONFIG_FILE` for the child and the file profiles are discovered from.
    /// `None` means the CLI default location under the home directory.
    pub config_file: Option<PathBuf>,
    /// Extra variables for the child, applied last (tests point the CLI at temporary files).
    pub extra_env: Vec<(OsString, OsString)>,
    /// Timeout for `export-credentials` (30 s in production).
    pub export_timeout: Duration,
    /// Timeout for the interactive `sso login`.
    pub sign_in_timeout: Duration,
}

impl Default for AwsCliConfig {
    fn default() -> Self {
        Self {
            program: None,
            leading_args: Vec::new(),
            config_file: None,
            extra_env: Vec::new(),
            export_timeout: Duration::from_secs(30),
            sign_in_timeout: Duration::from_secs(600),
        }
    }
}

impl AwsCliConfig {
    pub(crate) fn program_path(&self) -> Option<PathBuf> {
        match &self.program {
            Some(p) => Some(p.clone()),
            None => std::env::var_os("PATH").and_then(|p| find_in_path(&p)),
        }
    }

    /// The config file the child will look at, from the child's own environment.
    pub(crate) fn child_config_path(&self) -> Option<PathBuf> {
        let env = self.child_env();
        resolve_config_path(
            |k| {
                env.iter()
                    .rev()
                    .find(|(n, _)| n.to_string_lossy().eq_ignore_ascii_case(k))
                    .map(|(_, v)| v.clone())
            },
            cfg!(windows),
        )
    }

    pub(crate) fn child_env(&self) -> Vec<(OsString, OsString)> {
        let mut env = allowed_env(std::env::vars_os());
        if let Some(cfg) = &self.config_file {
            env.retain(|(k, _)| !k.to_string_lossy().eq_ignore_ascii_case("AWS_CONFIG_FILE"));
            env.push((
                OsString::from("AWS_CONFIG_FILE"),
                cfg.clone().into_os_string(),
            ));
        }
        for (k, v) in &self.extra_env {
            env.retain(|(ek, _)| !ek.eq_ignore_ascii_case(k));
            env.push((k.clone(), v.clone()));
        }
        env
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn env_allow_list_drops_credentials_and_unknown_vars() {
        let vars = [
            ("PATH", "p"),
            ("path", "p2"),
            ("AWS_SECRET_ACCESS_KEY", "x"),
            ("AWS_SESSION_TOKEN", "x"),
            ("RUST_LOG", "debug"),
            ("AWS_CONFIG_FILE", "c"),
            ("HTTPS_PROXY", "h"),
        ]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
        let kept: Vec<String> = allowed_env(vars)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, ["PATH", "path", "AWS_CONFIG_FILE", "HTTPS_PROXY"]);
    }

    #[test]
    fn production_config_neither_sets_nor_alters_aws_config_file() {
        // startup.rs builds the adapter with `AwsCliConfig { program, ..default() }`: the child
        // gets exactly the allow-listed variables of the app's own environment, nothing added.
        let cfg = AwsCliConfig {
            program: Some(PathBuf::from("/usr/local/bin/aws")),
            ..AwsCliConfig::default()
        };
        assert!(cfg.config_file.is_none() && cfg.extra_env.is_empty());
        assert_eq!(cfg.child_env(), allowed_env(std::env::vars_os()));
    }

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: Vec<(String, OsString)> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OsString::from(v)))
            .collect();
        move |k| map.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
    }

    #[test]
    fn config_path_on_a_mac_uses_home_dot_aws_config() {
        let p = resolve_config_path(env_of(&[("HOME", "/Users/test")]), false);
        assert_eq!(
            p,
            Some(Path::new("/Users/test").join(".aws").join("config"))
        );
    }

    #[test]
    fn config_path_honours_aws_config_file_like_the_cli() {
        let env = env_of(&[
            ("HOME", "/Users/test"),
            ("AWS_CONFIG_FILE", "/work/aws.cfg"),
        ]);
        assert_eq!(
            resolve_config_path(env, false),
            Some(PathBuf::from("/work/aws.cfg"))
        );
        let env = env_of(&[("HOME", "/Users/test"), ("AWS_CONFIG_FILE", "~/cfg/aws")]);
        assert_eq!(
            resolve_config_path(env, false),
            Some(Path::new("/Users/test").join("cfg/aws"))
        );
    }

    #[test]
    fn config_path_empty_values_count_as_unset() {
        let env = env_of(&[("HOME", "/Users/test"), ("AWS_CONFIG_FILE", "")]);
        assert_eq!(
            resolve_config_path(env, false),
            Some(Path::new("/Users/test").join(".aws").join("config"))
        );
        assert_eq!(resolve_config_path(env_of(&[("HOME", "")]), false), None);
        assert_eq!(resolve_config_path(env_of(&[]), false), None);
    }

    #[test]
    fn config_path_on_windows_prefers_userprofile() {
        let env = env_of(&[("USERPROFILE", "C:\\Users\\t"), ("HOME", "/home/x")]);
        assert_eq!(
            resolve_config_path(env, true),
            Some(Path::new("C:\\Users\\t").join(".aws").join("config"))
        );
        let env = env_of(&[("HOMEDRIVE", "C:"), ("HOMEPATH", "\\Users\\t")]);
        assert_eq!(
            resolve_config_path(env, true),
            Some(Path::new("C:\\Users\\t").join(".aws").join("config"))
        );
    }

    #[test]
    fn child_env_keeps_home_and_the_locale_the_cli_needs_on_a_mac() {
        let vars = [
            ("HOME", "/Users/t"),
            ("USER", "t"),
            ("LANG", "en_US.UTF-8"),
            ("PATH", "/usr/bin"),
            ("SOME_SECRET", "x"),
        ]
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
        let kept: Vec<String> = allowed_env(vars)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, ["HOME", "USER", "LANG", "PATH"]);
    }
    #[test]
    fn find_in_path_skips_relative_entries() {
        let dir = std::env::temp_dir().join("spiceconex-find-aws");
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let exe = dir.join(format!("aws{}", std::env::consts::EXE_SUFFIX));
        assert!(std::fs::write(&exe, b"").is_ok());
        let joined = std::env::join_paths([PathBuf::from("."), PathBuf::from(""), dir.clone()]);
        assert_eq!(joined.ok().and_then(|p| find_in_path(&p)), Some(exe));
        let relative_only = std::env::join_paths([PathBuf::from(".")]);
        assert_eq!(relative_only.ok().and_then(|p| find_in_path(&p)), None);
        assert!(std::fs::remove_dir_all(&dir).is_ok());
    }
}
