//! `AwsConfigFile` over the AWS CLI (ADR-0019): values are read with `aws configure get` and
//! written with `aws configure set`, always as argument vectors with the cleaned environment.
//! The app never edits the config file itself. It only copies it to a backup before a write.
use crate::cli::AwsCliConfig;
use crate::export::ExportCredentialsSource;
use core::error::AppError;
use core::ports::AwsConfigFile;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

/// Profiles read at the same time.
const READ_CONCURRENCY: usize = 8;
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

pub struct CliConfigFile {
    cli: ExportCredentialsSource,
}

impl CliConfigFile {
    pub fn new(config: AwsCliConfig) -> Self {
        Self {
            cli: ExportCredentialsSource::new(config),
        }
    }
    fn file(&self) -> Option<PathBuf> {
        self.cli.cli_config().child_config_path()
    }
}

/// First line of `aws configure get`, or `None` when unset (exit 1), failing or timed out.
async fn get_value(mut cmd: Command) -> Option<String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let child = cmd.spawn().ok()?;
    let out = tokio::time::timeout(CALL_TIMEOUT, child.wait_with_output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let v = text.lines().next()?.trim();
    (!v.is_empty()).then(|| v.to_owned())
}

impl AwsConfigFile for CliConfigFile {
    fn path(&self) -> Option<String> {
        self.file().map(|p| p.display().to_string())
    }

    async fn read(
        &self,
        profiles: &[String],
        keys: &[&'static str],
    ) -> Result<Vec<Vec<Option<String>>>, AppError> {
        let mut out = vec![vec![None; keys.len()]; profiles.len()];
        let jobs: Vec<(usize, usize)> = (0..profiles.len())
            .flat_map(|p| (0..keys.len()).map(move |k| (p, k)))
            .collect();
        for chunk in jobs.chunks(READ_CONCURRENCY * keys.len().max(1)) {
            let mut set = tokio::task::JoinSet::new();
            for &(p, k) in chunk {
                let cmd =
                    self.cli
                        .command(&["configure", "get", keys[k], "--profile", &profiles[p]])?;
                set.spawn(async move { (p, k, get_value(cmd).await) });
            }
            while let Some(Ok((p, k, v))) = set.join_next().await {
                out[p][k] = v;
            }
        }
        Ok(out)
    }

    async fn backup(&self, suffix: &str) -> Result<Option<String>, AppError> {
        let Some(path) = self.file() else {
            return Err(AppError::store(
                "No AWS config path: neither AWS_CONFIG_FILE nor a home directory is set",
            ));
        };
        if !path.is_file() {
            return Ok(None);
        }
        let mut n = 1;
        let target = loop {
            let mut name = OsString::from(path.as_os_str());
            name.push(suffix);
            if n > 1 {
                name.push(format!("-{n}"));
            }
            let candidate = PathBuf::from(name);
            if !candidate.exists() {
                break candidate;
            }
            n += 1;
            if n > 100 {
                return Err(AppError::store("Too many backups with the same timestamp"));
            }
        };
        tokio::fs::copy(&path, &target).await.map_err(|e| {
            AppError::new(
                core::error::ErrorKind::StoreError,
                "Could not back up the AWS config file. Nothing was written.",
                &e.to_string(),
                true,
            )
        })?;
        Ok(Some(target.display().to_string()))
    }

    async fn set(&self, profile: &str, key: &str, value: &str) -> Result<(), AppError> {
        let cmd = self
            .cli
            .command(&["configure", "set", key, value, "--profile", profile])?;
        let out = self
            .cli
            .capture(cmd, CALL_TIMEOUT, &CancellationToken::new())
            .await?;
        if out.status.success() {
            Ok(())
        } else {
            Err(AppError::credential_error(
                "The AWS CLI could not write the config file",
                &String::from_utf8_lossy(&out.stderr),
            ))
        }
    }
}
