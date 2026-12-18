//! `CredentialSource` over `aws configure export-credentials` and `aws sso login`.
use crate::cli::AwsCliConfig;
use core::applog;
use core::error::AppError;
use core::ports::{
    CliDiagnostics, CliRunInfo, ConfigFileState, CredentialSource, Credentials, ProfileInfo,
    ProfileKind, ProfileReport,
};
use core::redact::{redact, redact_keeping};
use core::secret::Secret;
use std::process::{Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

/// Exit codes of the CLI for an expired or missing SSO token. Spike S3 saw 255. Current AWS CLI v2
/// wraps every `export-credentials` failure in a `ConfigurationError`, which exits 253
/// (`awscli/constants.py` `CONFIGURATION_ERROR_RC`, `customizations/configure/exportcreds.py`).
const SSO_EXPIRED_EXITS: [i32; 2] = [253, 255];
/// Lower-case stderr fragments of a missing or expired SSO token. "Error loading SSO Token: Token
/// for <sso-session> does not exist", "Error when retrieving token from sso: Token has expired and
/// refresh failed", "The SSO session associated with this profile has expired ...".
const SSO_EXPIRED_MARKS: [&str; 3] = ["sso token", "token from sso", "sso session associated"];

/// Last runs shown by the Diagnostics panel.
#[derive(Default)]
struct RunLog {
    list_profiles: Option<CliRunInfo>,
    sso_login: Option<CliRunInfo>,
}

/// Longest stderr kept for the diagnostics of one run, in bytes.
const STDERR_KEEP: usize = 2000;
/// Most output read from one child, per stream. The rest is read and dropped.
const OUTPUT_CAP: usize = 4 * 1024 * 1024;
/// How long output may keep arriving after the CLI itself has exited. A browser opener that
/// inherited the pipes can hold them open for much longer: the app waits for the exit, not for EOF.
const DRAIN_GRACE: Duration = Duration::from_millis(300);

pub struct ExportCredentialsSource {
    config: AwsCliConfig,
    runs: Mutex<RunLog>,
}

/// Read a stream into a shared buffer, keeping at most `OUTPUT_CAP` bytes.
async fn drain<R: AsyncRead + Unpin>(mut r: R, into: Arc<Mutex<Vec<u8>>>) {
    let mut chunk = [0u8; 8192];
    loop {
        match r.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if let Ok(mut b) = into.lock() {
                    let room = OUTPUT_CAP.saturating_sub(b.len());
                    b.extend_from_slice(&chunk[..n.min(room)]);
                }
            }
        }
    }
}

fn taken(b: &Arc<Mutex<Vec<u8>>>) -> Vec<u8> {
    b.lock().map(|g| g.clone()).unwrap_or_default()
}

/// Redacted, bounded text of stderr for the log and the diagnostics.
fn stderr_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim();
    let start = text.len().saturating_sub(STDERR_KEEP);
    let start = (start..=text.len())
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(text.len());
    redact(&text[start..])
}

impl ExportCredentialsSource {
    pub fn new(config: AwsCliConfig) -> Self {
        Self {
            config,
            runs: Mutex::new(RunLog::default()),
        }
    }
    fn record(&self, f: impl FnOnce(&mut RunLog)) {
        if let Ok(mut g) = self.runs.lock() {
            f(&mut g);
        }
    }
    pub(crate) fn cli_config(&self) -> &AwsCliConfig {
        &self.config
    }

    pub(crate) fn command(&self, cli_args: &[&str]) -> Result<Command, AppError> {
        let program = self.config.program_path().ok_or_else(|| {
            AppError::credential_error(
                "AWS CLI not found. Install AWS CLI v2 or set its path in settings.",
                "aws executable not found",
            )
        })?;
        let mut cmd = Command::new(program);
        cmd.args(&self.config.leading_args)
            .args(cli_args)
            .env_clear()
            .envs(self.config.child_env())
            .stdin(Stdio::null())
            .kill_on_drop(true);
        Ok(cmd)
    }

    /// Run a command to completion with a timeout, killing the child on cancel, timeout or drop.
    /// Waits for the process to exit, not for the end of its pipes: a grandchild (the browser
    /// opener of `sso login`) that inherited them cannot hold the call. Logs program, argv, exit
    /// code, duration and redacted stderr.
    pub(crate) async fn capture(
        &self,
        mut cmd: Command,
        limit: Duration,
        cancel: &CancellationToken,
    ) -> Result<Output, AppError> {
        let program = cmd.as_std().get_program().to_string_lossy().into_owned();
        let argv: Vec<String> = cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let line = format!("{program} {}", argv.join(" "));
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let started = Instant::now();
        let mut child = cmd.spawn().map_err(|e| {
            applog::error("cli", &format!("start failed: {line}: {e}"));
            AppError::credential_error("Could not start the AWS CLI", &redact(&e.to_string()))
        })?;
        applog::info("cli", &format!("start: {line}"));
        let out_buf = Arc::new(Mutex::new(Vec::new()));
        let err_buf = Arc::new(Mutex::new(Vec::new()));
        let readers: Vec<_> = [
            child
                .stdout
                .take()
                .map(|s| tokio::spawn(drain(s, out_buf.clone()))),
            child
                .stderr
                .take()
                .map(|s| tokio::spawn(drain(s, err_buf.clone()))),
        ]
        .into_iter()
        .flatten()
        .collect();
        let waited = tokio::select! {
            () = cancel.cancelled() => None,
            r = tokio::time::timeout(limit, child.wait()) => Some(r),
        };
        let finish = |reason: &str| {
            applog::warn(
                "cli",
                &format!(
                    "{reason} after {} ms: {line}; stderr: {}",
                    started.elapsed().as_millis(),
                    stderr_text(&taken(&err_buf))
                ),
            );
        };
        let status = match waited {
            None => {
                let _ = child.kill().await;
                finish("cancelled");
                for r in &readers {
                    r.abort();
                }
                return Err(AppError::cancelled());
            }
            Some(Err(_)) => {
                let _ = child.kill().await;
                finish("timed out");
                for r in &readers {
                    r.abort();
                }
                return Err(AppError::credential_error(
                    "The AWS CLI did not answer in time",
                    "the CLI call timed out",
                ));
            }
            Some(Ok(Err(e))) => {
                for r in &readers {
                    r.abort();
                }
                return Err(AppError::credential_error(
                    "The AWS CLI failed",
                    &redact(&e.to_string()),
                ));
            }
            Some(Ok(Ok(s))) => s,
        };
        for r in readers {
            let stop = r.abort_handle();
            let _ = tokio::time::timeout(DRAIN_GRACE, r).await;
            stop.abort();
        }
        let out = Output {
            status,
            stdout: taken(&out_buf),
            stderr: taken(&err_buf),
        };
        applog::info(
            "cli",
            &format!(
                "exit {} after {} ms: {line}{}",
                status.code().map_or("signal".to_owned(), |c| c.to_string()),
                started.elapsed().as_millis(),
                if out.stderr.is_empty() {
                    String::new()
                } else {
                    format!("; stderr: {}", stderr_text(&out.stderr))
                }
            ),
        );
        Ok(out)
    }
    /// Profiles exactly as `aws configure list-profiles` prints them, then sorted (case-insensitive,
    /// `default` first, stable). The config file is not read. The kind comes from `aws configure get`.
    /// A missing CLI is an error, not a file fallback. Profile names are never redacted.
    async fn read_report(&self) -> Result<ProfileReport, AppError> {
        let cmd = self.command(&["configure", "list-profiles"])?;
        let started = Instant::now();
        let out = match self
            .capture(cmd, Duration::from_secs(30), &CancellationToken::new())
            .await
        {
            Ok(o) => o,
            Err(e) => {
                self.record(|r| {
                    r.list_profiles = Some(CliRunInfo {
                        exit_code: None,
                        detail: redact(&e.detail_redacted),
                    });
                });
                return Err(e);
            }
        };
        self.record(|r| {
            r.list_profiles = Some(CliRunInfo {
                exit_code: out.status.code(),
                detail: stderr_text(&out.stderr),
            });
        });
        if !out.status.success() {
            return Err(AppError::credential_error(
                "The AWS CLI could not list profiles",
                &String::from_utf8_lossy(&out.stderr),
            ));
        }
        let mut names: Vec<String> = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let name = line.trim();
            if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
                continue;
            }
            names.push(name.to_owned());
        }
        names.sort_by_cached_key(|n| (n != "default", n.to_lowercase()));
        names.dedup();
        let config_path = self.config.child_config_path();
        let parsed = format!(
            "list-profiles parsed {} profile(s) from {} stdout byte(s) in {} ms; config file {}",
            names.len(),
            out.stdout.len(),
            started.elapsed().as_millis(),
            config_path
                .as_ref()
                .map_or("unknown".to_owned(), |p| p.display().to_string())
        );
        if names.is_empty() {
            applog::warn("profiles", &parsed);
        } else {
            applog::info("profiles", &parsed);
        }
        // The kind is not looked up: one CLI start per key and profile made the list, sign-in and
        // select context take minutes with dozens of profiles.
        let profiles: Vec<ProfileInfo> = names
            .into_iter()
            .map(|name| ProfileInfo {
                name,
                kind: ProfileKind::Unknown,
            })
            .collect(); // Only `default` and no config file where the CLI looks: say where it looked. The file is
                        // not read, only checked for existence.
        let path = config_path;
        let missing = profiles.iter().all(|p| p.name == "default")
            && path.as_ref().is_some_and(|p| !p.is_file());
        Ok(ProfileReport {
            path: path.map(|p| p.display().to_string()),
            state: if missing {
                ConfigFileState::NotFound
            } else {
                ConfigFileState::Builtin
            },
            profiles,
            skipped: Vec::new(),
        })
    }
}
impl ExportCredentialsSource {
    /// Why `aws sso login` failed, without reading its output: a profile whose sso-session section
    /// is missing fails the same way in `export-credentials`, which says so. Any credentials that
    /// call returns are dropped at once.
    async fn sign_in_failure(&self, profile: &str) -> AppError {
        match self.resolve(profile, &CancellationToken::new()).await {
            Err(e) if e.user_message.contains(MISSING_SSO_SESSION_TEXT) => e,
            _ => AppError::credential_error("Sign in failed", "sso login exited with an error"),
        }
    }

    /// `aws configure get <key> --profile <profile>`, first line, or `None` when unset or failing.
    async fn config_value(&self, key: &str, profile: &str) -> Option<String> {
        let cmd = self
            .command(&["configure", "get", key, "--profile", profile])
            .ok()?;
        let out = self
            .capture(cmd, Duration::from_secs(20), &CancellationToken::new())
            .await
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let v = text.lines().next()?.trim();
        (!v.is_empty()).then(|| v.to_owned())
    }
}
/// Config keys that decide a profile's kind, in priority order.
const KIND_KEYS: [(&str, ProfileKind); 5] = [
    ("mfa_serial", ProfileKind::MfaUnsupported),
    ("sso_session", ProfileKind::Sso),
    ("sso_start_url", ProfileKind::Sso),
    ("role_arn", ProfileKind::Role),
    ("credential_process", ProfileKind::Process),
];
/// The kind of one profile: the first key in `KIND_KEYS` that `aws configure get` finds. One
/// command per key, same order as `KIND_KEYS`. Static when none is set or the CLI fails.
async fn kind_of(cmds: Vec<Command>) -> ProfileKind {
    for ((_, kind), mut cmd) in KIND_KEYS.iter().zip(cmds) {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        let Ok(mut child) = cmd.spawn() else {
            return ProfileKind::Static;
        };
        match tokio::time::timeout(Duration::from_secs(20), child.wait()).await {
            Ok(Ok(status)) if status.success() => return *kind,
            Ok(_) => {}
            Err(_) => {
                let _ = child.kill().await;
            }
        }
    }
    ProfileKind::Static
}
/// `names` are the profile and sso-session names. They are not secrets and are shown in full in
/// the detail (the base64-run rule would mask a long one); everything else is redacted.
fn map_failure(out: &Output, names: &[&str], config: Option<&std::path::Path>) -> AppError {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let lower = stderr.to_lowercase();
    let sso = out
        .status
        .code()
        .is_some_and(|c| SSO_EXPIRED_EXITS.contains(&c))
        && SSO_EXPIRED_MARKS.iter().any(|m| lower.contains(m));
    if lower.contains(MISSING_SSO_SESSION_MARK) {
        return missing_sso_session(&stderr, names, config);
    }
    let mut e = if sso {
        AppError::sign_in_required("")
    } else {
        AppError::credential_error("The AWS CLI could not provide credentials", "")
    };
    e.detail_redacted = redact_keeping(stderr.trim(), names);
    e
}

/// Lower-case stderr of the CLI when a profile names an `sso_session` that has no
/// `[sso-session NAME]` section in the AWS config file (botocore `InvalidConfigError`).
const MISSING_SSO_SESSION_MARK: &str = "the specified sso-session does not exist";
/// Part of the message the app shows for that case.
const MISSING_SSO_SESSION_TEXT: &str = "which is not defined in your AWS config file";

/// A configuration problem in the user's AWS config file, not a sign-in problem: signing in
/// cannot work until the section exists. SpiceConex never writes the AWS config file.
fn missing_sso_session(stderr: &str, names: &[&str], config: Option<&std::path::Path>) -> AppError {
    let profile = names.first().copied().unwrap_or_default();
    let session = names
        .get(1)
        .copied()
        .map_or_else(|| "(unknown)".to_owned(), |s| format!("\"{s}\""));
    // The file the CLI child read. If it is not the file your terminal uses (AWS_CONFIG_FILE set
    // in a shell profile is not seen by an app started from Finder or the Dock), that is the cause.
    // A placeholder keeps the path out of the long-run rule: it is redacted on its own with
    // `redact_path` (Unix temp and home paths are one long base64-shaped run).
    const PATH_MARK: &str = "<<config-path>>";
    let read = if config.is_some() {
        format!(" (the AWS CLI read {PATH_MARK})")
    } else {
        String::new()
    };
    let text = format!(
        "Profile \"{profile}\" uses sso-session {session}, {MISSING_SSO_SESSION_TEXT}{read}. \
         Add the [sso-session] section (run \"aws configure sso-session\", or \"aws configure sso --profile {profile}\") \
         or fix the profile's sso_session line, then sign in again. SpiceConex does not change the AWS config file."
    );
    let mut message = redact_keeping(&text, names);
    if let Some(p) = config {
        message = message.replace(
            PATH_MARK,
            &core::redact::redact_path(&p.display().to_string()),
        );
    }
    let mut e = AppError::credential_error("", "");
    e.user_message = message;
    e.detail_redacted = redact_keeping(stderr.trim(), names);
    e
}

fn parse_credentials(stdout: &[u8]) -> Result<Credentials, AppError> {
    let bad = || {
        AppError::credential_error(
            "The AWS CLI returned credentials in an unexpected format",
            "invalid export-credentials JSON",
        )
    };
    let value: serde_json::Value = serde_json::from_slice(stdout).map_err(|_| bad())?;
    let text = |key: &str| value.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    let (Some(key_id), Some(secret)) = (text("AccessKeyId"), text("SecretAccessKey")) else {
        return Err(bad());
    };
    let expiration = match text("Expiration") {
        Some(t) => Some(OffsetDateTime::parse(&t, &Rfc3339).map_err(|_| bad())?),
        None => None,
    };
    Ok(Credentials {
        access_key_id: Secret::new(key_id),
        secret_access_key: Secret::new(secret),
        session_token: text("SessionToken").map(Secret::new),
        expiration,
    })
}

impl CredentialSource for ExportCredentialsSource {
    async fn list_profiles(&self) -> Result<Vec<ProfileInfo>, AppError> {
        Ok(self.read_report().await?.profiles)
    }

    async fn profile_report(&self) -> Result<ProfileReport, AppError> {
        self.read_report().await
    }
    async fn profile_region(&self, profile: &str) -> Option<String> {
        let region = self.config_value("region", profile).await;
        // `aws configure get` exits 1 with empty output when the key is unset: that is "no
        // region", not a failure. The UI then preselects eu-west-1.
        if region.is_none() {
            applog::info(
                "profiles",
                &format!("profile {profile} has no region set; the UI uses its default"),
            );
        }
        region
    }

    async fn resolve(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> Result<Credentials, AppError> {
        let probe = self.command(&["configure", "get", "mfa_serial", "--profile", profile])?;
        if kind_of(vec![probe]).await == ProfileKind::MfaUnsupported {
            return Err(AppError::unsupported(
                "Profiles with mfa_serial are not supported. Use an IAM Identity Center profile.",
            ));
        }
        let cmd = self.command(&[
            "configure",
            "export-credentials",
            "--profile",
            profile,
            "--format",
            "process",
        ])?;
        let out = self
            .capture(cmd, self.config.export_timeout, cancel)
            .await?;
        if !out.status.success() {
            let session = self.config_value("sso_session", profile).await;
            let mut names = vec![profile];
            names.extend(session.as_deref());
            let cfg = self.config.child_config_path();
            return Err(map_failure(&out, &names, cfg.as_deref()));
        }
        parse_credentials(&out.stdout)
    }

    async fn diagnostics(&self, profile: &str) -> CliDiagnostics {
        let cancel = CancellationToken::new();
        let aws_path = self.config.program_path().map(|p| p.display().to_string());
        let aws_version = match self.command(&["--version"]) {
            Ok(cmd) => self
                .capture(cmd, Duration::from_secs(15), &cancel)
                .await
                .ok()
                .map(|o| {
                    let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
                    text.push_str(&String::from_utf8_lossy(&o.stderr));
                    redact(text.lines().next().unwrap_or("").trim())
                }),
            Err(_) => None,
        };
        let configure_list = match self.command(&["configure", "list", "--profile", profile]) {
            Ok(cmd) => match self.capture(cmd, Duration::from_secs(15), &cancel).await {
                Ok(o) => mask_configure_list(&String::from_utf8_lossy(&o.stdout)),
                Err(e) => vec![format!("could not run: {}", redact(&e.detail_redacted))],
            },
            Err(e) => vec![e.user_message.clone()],
        };
        let (last_list_profiles, last_sso_login) = self
            .runs
            .lock()
            .map(|r| (r.list_profiles.clone(), r.sso_login.clone()))
            .unwrap_or_default();
        CliDiagnostics {
            aws_path,
            aws_version,
            config_path: self
                .config
                .child_config_path()
                .map(|p| redact(&p.display().to_string())),
            configure_list,
            last_list_profiles,
            last_sso_login,
        }
    }
    async fn sign_in(&self, profile: &str, cancel: &CancellationToken) -> Result<(), AppError> {
        let cmd = self.command(&["sso", "login", "--profile", profile])?;
        applog::info(
            "sign-in",
            &format!("running aws sso login --profile {profile}; waiting for the browser approval"),
        );
        // The CLI opens the browser itself and exits when the approval arrives. Its output is
        // drained (never parsed or kept except redacted stderr), and the wait is for the exit.
        let result = self.capture(cmd, self.config.sign_in_timeout, cancel).await;
        match result {
            Ok(out) => {
                self.record(|r| {
                    r.sso_login = Some(CliRunInfo {
                        exit_code: out.status.code(),
                        detail: stderr_text(&out.stderr),
                    });
                });
                if out.status.success() {
                    applog::info("sign-in", "aws sso login exited 0");
                    Ok(())
                } else {
                    applog::warn("sign-in", "aws sso login failed");
                    Err(self.sign_in_failure(profile).await)
                }
            }
            Err(e) => {
                self.record(|r| {
                    r.sso_login = Some(CliRunInfo {
                        exit_code: None,
                        detail: if e.kind == core::error::ErrorKind::Cancelled {
                            "cancelled".to_owned()
                        } else {
                            redact(&e.detail_redacted)
                        },
                    });
                });
                applog::warn(
                    "sign-in",
                    &format!("aws sso login did not finish: {:?}", e.kind),
                );
                if e.kind == core::error::ErrorKind::Cancelled {
                    Err(e)
                } else {
                    Err(AppError::credential_error(
                        "Sign in timed out or could not run",
                        &e.detail_redacted,
                    ))
                }
            }
        }
    }
}

/// `aws configure list` rows as `name: value [type, location]`. Values are masked except for the
/// profile name and the region; the CLI already masks keys, and nothing else is shown.
fn mask_configure_list(text: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for line in text.lines().skip(2) {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(name) = tokens.first() else {
            continue;
        };
        let (value, rest) = if tokens.get(1) == Some(&"<not") {
            ("(not set)".to_owned(), tokens.get(3..).unwrap_or_default())
        } else {
            let shown = if matches!(*name, "profile" | "region") {
                tokens.get(1).copied().unwrap_or("").to_owned()
            } else {
                "(set)".to_owned()
            };
            (shown, tokens.get(2..).unwrap_or_default())
        };
        rows.push(redact(&format!("{name}: {value} [{}]", rest.join(", "))));
    }
    rows
}
