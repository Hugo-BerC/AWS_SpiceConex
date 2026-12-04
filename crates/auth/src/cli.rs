//! How the AWS CLI is located and started: explicit path, argument vectors, cleaned environment.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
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

    pub(crate) fn config_path(&self) -> Option<PathBuf> {
        if let Some(p) = &self.config_file {
            return Some(p.clone());
        }
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(Path::new(&home).join(".aws").join("config"))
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
