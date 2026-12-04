//! Levelled, redacted, size-rotated diagnostic log (docs/10 section 8, docs/11 section 8).
use core::domain::audit::rfc3339;
use core::error::AppError;
use core::redact::redact;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
        }
    }
}

/// Tracing filter for SDK crates. Release builds are fixed at `warn`: `RUST_LOG` is ignored and
/// request or response bodies are never enabled. Debug builds honour `RUST_LOG`.
pub fn sdk_filter(release: bool, rust_log: Option<&str>) -> String {
    match (release, rust_log) {
        (false, Some(v)) if !v.trim().is_empty() => v.trim().to_owned(),
        _ => "warn".to_owned(),
    }
}

pub struct DiagnosticLog {
    dir: PathBuf,
    max_bytes: u64,
    max_files: usize,
    min_level: Level,
    lock: Mutex<()>,
}

impl DiagnosticLog {
    /// Production limits: 5 files of 5 MiB.
    pub const DEFAULT_MAX_BYTES: u64 = 5 * 1024 * 1024;
    pub const DEFAULT_MAX_FILES: usize = 5;

    pub fn open(dir: impl Into<PathBuf>, min_level: Level) -> Result<Self, AppError> {
        Self::open_with_limits(
            dir,
            min_level,
            Self::DEFAULT_MAX_BYTES,
            Self::DEFAULT_MAX_FILES,
        )
    }

    pub fn open_with_limits(
        dir: impl Into<PathBuf>,
        min_level: Level,
        max_bytes: u64,
        max_files: usize,
    ) -> Result<Self, AppError> {
        let dir = dir.into();
        fs::create_dir_all(&dir)
            .map_err(|e| AppError::store(&format!("cannot create log directory: {e}")))?;
        Ok(Self {
            dir,
            max_bytes,
            max_files: max_files.max(1),
            min_level,
            lock: Mutex::new(()),
        })
    }

    fn path(&self, n: usize) -> PathBuf {
        if n == 0 {
            self.dir.join("diagnostic.log")
        } else {
            self.dir.join(format!("diagnostic.log.{n}"))
        }
    }

    /// Shift `diagnostic.log` to `.1`, `.1` to `.2`, and so on. The oldest file is dropped.
    fn rotate(&self) -> std::io::Result<()> {
        let oldest = self.path(self.max_files - 1);
        if oldest.exists() {
            fs::remove_file(&oldest)?;
        }
        for n in (0..self.max_files - 1).rev() {
            let from = self.path(n);
            if from.exists() {
                fs::rename(&from, self.path(n + 1))?;
            }
        }
        Ok(())
    }

    /// Append one line. Free text is redacted first. Below the minimum level nothing is written.
    pub fn log(&self, level: Level, message: &str) -> Result<(), AppError> {
        if level > self.min_level {
            return Ok(());
        }
        let line = format!(
            "{} {} {}\n",
            rfc3339(OffsetDateTime::now_utc()),
            level.label(),
            redact(message).replace(['\r', '\n'], " ")
        );
        let _guard = self
            .lock
            .lock()
            .map_err(|_| AppError::store("log lock poisoned"))?;
        let write = || -> std::io::Result<()> {
            let current = self.path(0);
            let size = fs::metadata(&current).map_or(0, |m| m.len());
            if size > 0 && size + line.len() as u64 > self.max_bytes {
                self.rotate()?;
            }
            let mut f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&current)?;
            f.write_all(line.as_bytes())
        };
        write().map_err(|e| AppError::store(&format!("cannot write diagnostic log: {e}")))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("spiceconex-log-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn rotation_keeps_5_files_5mib() {
        assert_eq!(DiagnosticLog::DEFAULT_MAX_FILES, 5);
        assert_eq!(DiagnosticLog::DEFAULT_MAX_BYTES, 5 * 1024 * 1024);
        let d = dir("rotate");
        let log = DiagnosticLog::open_with_limits(&d, Level::Debug, 1024, 5).unwrap();
        for i in 0..200 {
            log.log(Level::Info, &format!("event {i} {}", "x".repeat(100)))
                .unwrap();
        }
        let mut names: Vec<String> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "diagnostic.log",
                "diagnostic.log.1",
                "diagnostic.log.2",
                "diagnostic.log.3",
                "diagnostic.log.4"
            ]
        );
        for n in &names {
            assert!(fs::metadata(d.join(n)).unwrap().len() <= 1024);
        }
        // The newest event is in the current file.
        assert!(fs::read_to_string(d.join("diagnostic.log"))
            .unwrap()
            .contains("event 199"));
    }

    #[test]
    fn free_text_is_redacted_and_single_line() {
        let d = dir("redact");
        let log = DiagnosticLog::open(&d, Level::Info).unwrap();
        log.log(
            Level::Warn,
            "failed AKIAABCDEFGHIJKLMNOP\nSecretAccessKey=abc123",
        )
        .unwrap();
        let text = fs::read_to_string(d.join("diagnostic.log")).unwrap();
        assert!(!text.contains("AKIAABCDEFGHIJKLMNOP"));
        assert!(!text.contains("abc123"));
        assert_eq!(text.lines().count(), 1);
    }

    #[test]
    fn levels_below_minimum_are_dropped() {
        let d = dir("levels");
        let log = DiagnosticLog::open(&d, Level::Warn).unwrap();
        log.log(Level::Info, "quiet").unwrap();
        log.log(Level::Error, "loud").unwrap();
        let text = fs::read_to_string(d.join("diagnostic.log")).unwrap();
        assert!(text.contains("loud") && !text.contains("quiet"));
    }

    #[test]
    fn release_ignores_rust_log() {
        assert_eq!(sdk_filter(true, Some("trace")), "warn");
        assert_eq!(sdk_filter(true, None), "warn");
        assert_eq!(
            sdk_filter(false, Some("aws_sdk_ssm=debug")),
            "aws_sdk_ssm=debug"
        );
        assert_eq!(sdk_filter(false, None), "warn");
        assert_eq!(sdk_filter(false, Some("  ")), "warn");
    }
}
