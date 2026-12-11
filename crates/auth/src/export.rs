//! `CredentialSource` over `aws configure export-credentials` and `aws sso login`.
use crate::cli::AwsCliConfig;
use crate::profiles::{parse_config, ParsedConfig};
use core::error::AppError;
use core::ports::{
    ConfigFileState, CredentialSource, Credentials, ProfileInfo, ProfileKind, ProfileReport,
};
use core::redact::redact;
use core::secret::Secret;
use std::process::{Output, Stdio};
use std::time::Duration;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

/// Exit code of the CLI for an expired or missing SSO token (spike S3).
const SSO_EXPIRED_EXIT: i32 = 255;
const SSO_EXPIRED_MARK: &str = "SSO Token";

pub struct ExportCredentialsSource {
    config: AwsCliConfig,
}

impl ExportCredentialsSource {
    pub fn new(config: AwsCliConfig) -> Self {
        Self { config }
    }

    fn command(&self, cli_args: &[&str]) -> Result<Command, AppError> {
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
    async fn capture(
        &self,
        mut cmd: Command,
        limit: Duration,
        cancel: &CancellationToken,
    ) -> Result<Output, AppError> {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = cmd.spawn().map_err(|e| {
            AppError::credential_error("Could not start the AWS CLI", &e.to_string())
        })?;
        tokio::select! {
            () = cancel.cancelled() => Err(AppError::cancelled()),
            r = tokio::time::timeout(limit, child.wait_with_output()) => match r {
                Err(_) => Err(AppError::credential_error(
                    "The AWS CLI did not answer in time",
                    "export-credentials timed out",
                )),
                Ok(Err(e)) => Err(AppError::credential_error("The AWS CLI failed", &e.to_string())),
                Ok(Ok(out)) => Ok(out),
            },
        }
    }

    /// Read the config file. A missing or unreadable file is a state of the report, not an error, so
    /// the UI can say which path was tried. Invalid UTF-8 is read lossily (only key names matter).
    async fn read_report(&self) -> ProfileReport {
        let Some(path) = self.config.config_path() else {
            return ProfileReport {
                path: None,
                state: ConfigFileState::NoPath,
                profiles: Vec::new(),
                skipped: Vec::new(),
            };
        };
        let shown = Some(path.display().to_string());
        let (state, parsed) = match tokio::fs::read(&path).await {
            Ok(bytes) => (
                ConfigFileState::Read,
                parse_config(&String::from_utf8_lossy(&bytes)),
            ),
            Err(e) => {
                let state = if e.kind() == std::io::ErrorKind::NotFound {
                    ConfigFileState::NotFound
                } else {
                    ConfigFileState::Unreadable
                };
                (
                    state,
                    ParsedConfig {
                        profiles: Vec::new(),
                        skipped: Vec::new(),
                    },
                )
            }
        };
        ProfileReport {
            path: shown,
            state,
            profiles: parsed.profiles,
            skipped: parsed.skipped,
        }
    }
}

fn map_failure(out: &Output) -> AppError {
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.code() == Some(SSO_EXPIRED_EXIT) && stderr.contains(SSO_EXPIRED_MARK) {
        return AppError::sign_in_required(&stderr);
    }
    AppError::credential_error("The AWS CLI could not provide credentials", &stderr)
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
        Ok(self.read_report().await.profiles)
    }

    async fn profile_report(&self) -> Result<ProfileReport, AppError> {
        Ok(self.read_report().await)
    }

    async fn resolve(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> Result<Credentials, AppError> {
        let profiles = self.read_report().await.profiles;
        if profiles
            .iter()
            .any(|p| p.name == profile && p.kind == ProfileKind::MfaUnsupported)
        {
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
            return Err(map_failure(&out));
        }
        parse_credentials(&out.stdout)
    }

    async fn sign_in(&self, profile: &str, cancel: &CancellationToken) -> Result<(), AppError> {
        let mut cmd = self.command(&["sso", "login", "--profile", profile])?;
        // The CLI output is never parsed or kept.
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| {
            AppError::credential_error("Could not start the AWS CLI", &redact(&e.to_string()))
        })?;
        tokio::select! {
            () = cancel.cancelled() => {
                let _ = child.kill().await;
                Err(AppError::cancelled())
            }
            r = tokio::time::timeout(self.config.sign_in_timeout, child.wait()) => match r {
                Err(_) => {
                    let _ = child.kill().await;
                    Err(AppError::credential_error("Sign in timed out", "sso login timed out"))
                }
                Ok(Ok(status)) if status.success() => Ok(()),
                Ok(Ok(_)) => Err(AppError::credential_error("Sign in failed", "sso login exited with an error")),
                Ok(Err(e)) => Err(AppError::credential_error("Sign in failed", &e.to_string())),
            },
        }
    }
}
