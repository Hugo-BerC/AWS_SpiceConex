//! Runs `<tool> --version` for preflight. Argument vector only, absolute program path, cleaned
//! environment, hard timeout, no shell. This module never downloads or installs anything: a
//! missing tool is reported and the UI shows an install link (docs/09 section 8, MVP criterion 11).
use crate::plugin::{filter_env, resolve_plugin_path};
use core::domain::preflight::Tool;
use core::error::AppError;
use core::ports::ToolProbe;
use core::redact::redact;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long `--version` may run.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Output kept from the tool, in bytes.
const MAX_OUTPUT: u64 = 2048;

/// Real `ToolProbe`. Paths are settings overrides; without one the tool is searched on `PATH`.
#[derive(Debug, Clone, Default)]
pub struct ExecToolProbe {
    pub aws_cli_path: Option<PathBuf>,
    pub plugin_path: Option<PathBuf>,
    /// Extra variables for the child, applied last (tests only).
    pub extra_env: Vec<(String, String)>,
    /// Timeout override. `None` means `PROBE_TIMEOUT`.
    pub timeout: Option<Duration>,
}

impl ExecToolProbe {
    fn resolve(&self, tool: Tool) -> Result<PathBuf, AppError> {
        // PATH plus the installers' directories: a Finder-launched macOS app has a minimal PATH.
        let path_var = Some(crate::plugin::app_search_path());
        match tool {
            Tool::Plugin => {
                let cwd = std::env::current_dir().ok();
                resolve_plugin_path(self.plugin_path.as_deref(), path_var, cwd.as_deref())
            }
            Tool::AwsCli => resolve_cli(self.aws_cli_path.as_deref(), path_var.as_deref()),
        }
    }
}

/// Absolute CLI path: the override if it is an absolute file, else the first absolute `PATH` hit.
fn resolve_cli(
    override_path: Option<&Path>,
    path_var: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, AppError> {
    if let Some(p) = override_path {
        return if p.is_absolute() && p.is_file() {
            Ok(p.to_path_buf())
        } else {
            Err(AppError::launch_failed(
                "AWS CLI path override is not an absolute path to a file",
            ))
        };
    }
    let file = format!("aws{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(path_var.unwrap_or_default())
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&file))
        .find(|c| c.is_file())
        .ok_or_else(|| AppError::launch_failed("aws was not found on PATH"))
}

impl ToolProbe for ExecToolProbe {
    fn run_version(&self, tool: Tool) -> Result<String, AppError> {
        let program = self.resolve(tool)?;
        let mut cmd = Command::new(&program);
        cmd.arg("--version")
            .env_clear()
            .envs(filter_env(std::env::vars_os()))
            .envs(self.extra_env.iter().cloned())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: no console flash from a GUI app.
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| {
            AppError::launch_failed(&format!("could not run {}: {e}", tool.label()))
        })?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::launch_failed("no output pipe"))?;
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = (&mut stdout).take(MAX_OUTPUT).read_to_end(&mut buf);
            buf
        });
        let deadline = Instant::now() + self.timeout.unwrap_or(PROBE_TIMEOUT);
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::launch_failed(&format!(
                        "{} --version timed out",
                        tool.label()
                    )));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => {
                    return Err(AppError::launch_failed(&format!(
                        "could not wait for {}: {e}",
                        tool.label()
                    )))
                }
            }
        };
        let bytes = reader.join().unwrap_or_default();
        if !status.success() {
            return Err(AppError::launch_failed(&format!(
                "{} --version exited with an error",
                tool.label()
            )));
        }
        Ok(redact(String::from_utf8_lossy(&bytes).trim()))
    }
}
