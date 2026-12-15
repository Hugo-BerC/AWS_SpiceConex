//! Demo stand-in for the AWS CLI config file (ADR-0019): the profiles live in memory and are
//! mirrored to a file in a temporary directory, never the user's AWS config. No process is
//! started and no network call is made.
use spice_core::error::AppError;
use spice_core::fakes::FakeConfigFile;
use spice_core::ports::{AwsConfigFile, CredentialSource, Credentials, ProfileInfo};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub struct DemoConfigFile {
    inner: FakeConfigFile,
    file: PathBuf,
}

impl DemoConfigFile {
    /// `file` is the temporary config path. It is created on the first write.
    pub fn new(file: PathBuf) -> Self {
        Self {
            inner: FakeConfigFile::default(),
            file,
        }
    }
    /// `<temp>/spiceconex-demo-<pid>/config`.
    pub fn temp() -> Self {
        Self::new(
            std::env::temp_dir()
                .join(format!("spiceconex-demo-{}", std::process::id()))
                .join("config"),
        )
    }
    pub fn file(&self) -> &Path {
        &self.file
    }
    fn render(&self) -> String {
        let profiles = self
            .inner
            .profiles
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let mut out = String::new();
        for (name, keys) in profiles {
            let _ = writeln!(out, "[profile {name}]");
            for (k, v) in keys {
                let _ = writeln!(out, "{k} = {v}");
            }
            out.push('\n');
        }
        out
    }
}

fn store_err(e: &std::io::Error) -> AppError {
    AppError::store(&e.to_string())
}

impl CredentialSource for DemoConfigFile {
    async fn list_profiles(&self) -> Result<Vec<ProfileInfo>, AppError> {
        self.inner.list_profiles().await
    }
    async fn resolve(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> Result<Credentials, AppError> {
        self.inner.resolve(profile, cancel).await
    }
    async fn sign_in(&self, profile: &str, cancel: &CancellationToken) -> Result<(), AppError> {
        self.inner.sign_in(profile, cancel).await
    }
}

impl AwsConfigFile for DemoConfigFile {
    fn path(&self) -> Option<String> {
        Some(self.file.display().to_string())
    }
    async fn read(
        &self,
        profiles: &[String],
        keys: &[&'static str],
    ) -> Result<Vec<Vec<Option<String>>>, AppError> {
        self.inner.read(profiles, keys).await
    }
    async fn backup(&self, suffix: &str) -> Result<Option<String>, AppError> {
        if !self.file.is_file() {
            return Ok(None);
        }
        let mut target = self.file.clone().into_os_string();
        target.push(suffix);
        let target = PathBuf::from(target);
        std::fs::copy(&self.file, &target).map_err(|e| store_err(&e))?;
        Ok(Some(target.display().to_string()))
    }
    async fn set(&self, profile: &str, key: &str, value: &str) -> Result<(), AppError> {
        self.inner.set(profile, key, value).await?;
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| store_err(&e))?;
        }
        std::fs::write(&self.file, self.render()).map_err(|e| store_err(&e))
    }
}
