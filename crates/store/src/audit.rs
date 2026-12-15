//! Hash-chained JSON Lines audit log (docs/10 section 8). Fail closed: any failure is `AuditUnavailable`.
use crate::fsutil::{
    atomic_write, create_private_dir, ensure_private_file, open_private_append, sync_dir,
};
use core::domain::audit::{verify_chain, AuditEntry, AuditRecord};
use core::error::AppError;
use core::ports::AuditSink;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Default size at which a new audit file is started.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// Name of the head anchor file: last sequence number and hash, written after each record.
const ANCHOR_FILE: &str = "audit.head";
#[derive(Serialize, Deserialize)]
struct Anchor {
    seq: u64,
    hash: String,
}
struct State {
    last: Option<AuditRecord>,
    /// Index of the file being appended to.
    file_index: u64,
}

pub struct FileAuditSink {
    dir: PathBuf,
    max_file_bytes: u64,
    state: Mutex<State>,
}

fn unavailable(what: &str, e: &dyn std::fmt::Display) -> AppError {
    AppError::audit_unavailable(&format!("{what}: {e}"))
}

/// Audit files in chain order: `audit-<YYYYMMDD>-<N>.jsonl`, sorted by `N`.
fn audit_files(dir: &Path) -> Result<Vec<(u64, PathBuf)>, AppError> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| unavailable("cannot list audit directory", &e))? {
        let path = entry
            .map_err(|e| unavailable("cannot list audit directory", &e))?
            .path();
        let index = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("audit-")?.strip_suffix(".jsonl"))
            .and_then(|n| n.rsplit('-').next()?.parse::<u64>().ok());
        if let Some(i) = index {
            files.push((i, path));
        }
    }
    files.sort_by_key(|(i, _)| *i);
    Ok(files)
}

/// Parse the complete lines of one file. A trailing partial line (crash mid-write) is ignored.
fn read_records(path: &Path) -> Result<(Vec<AuditRecord>, usize), AppError> {
    let bytes = fs::read(path).map_err(|e| unavailable("cannot read audit file", &e))?;
    let complete = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    let mut records = Vec::new();
    for line in bytes[..complete]
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
    {
        let r: AuditRecord =
            serde_json::from_slice(line).map_err(|e| unavailable("corrupt audit record", &e))?;
        records.push(r);
    }
    Ok((records, complete))
}

impl FileAuditSink {
    /// Open (creating the directory if needed) and recover the chain head. A trailing partial line
    /// left by a crash is cut off so it cannot corrupt the next record.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, AppError> {
        Self::open_with_limit(dir, DEFAULT_MAX_FILE_BYTES)
    }

    pub fn open_with_limit(dir: impl Into<PathBuf>, max_file_bytes: u64) -> Result<Self, AppError> {
        let dir = dir.into();
        create_private_dir(&dir).map_err(|e| unavailable("cannot create audit directory", &e))?;
        let files = audit_files(&dir)?;
        for (_, path) in &files {
            ensure_private_file(path).map_err(|e| unavailable("cannot restrict audit file", &e))?;
        }
        let mut last = None;
        let mut file_index = 0;
        for (i, path) in files.iter().rev() {
            file_index = *i;
            let (records, complete) = read_records(path)?;
            let len = fs::metadata(path)
                .map_err(|e| unavailable("cannot stat audit file", &e))?
                .len();
            if usize::try_from(len) != Ok(complete) {
                let f = OpenOptions::new()
                    .write(true)
                    .open(path)
                    .map_err(|e| unavailable("cannot repair audit file", &e))?;
                f.set_len(complete as u64)
                    .and_then(|()| f.sync_all())
                    .map_err(|e| unavailable("cannot repair audit file", &e))?;
            }
            if let Some(r) = records.into_iter().next_back() {
                last = Some(r);
                break;
            }
        }
        let sink = Self {
            dir,
            max_file_bytes,
            state: Mutex::new(State { last, file_index }),
        };
        sink.check_integrity()?;
        Ok(sink)
    }

    /// B36: verify the whole chain and compare the head with the anchor. A broken chain, or a
    /// head older than the anchor (truncated tail or deleted files), fails closed.
    fn check_integrity(&self) -> Result<(), AppError> {
        let records = self.read_all_sync()?;
        if let Err(i) = verify_chain(&records) {
            return Err(AppError::audit_unavailable(&format!(
                "audit chain broken at record {i}"
            )));
        }
        let anchor = match fs::read(self.dir.join(ANCHOR_FILE)) {
            Ok(b) => Some(
                serde_json::from_slice::<Anchor>(&b)
                    .map_err(|e| unavailable("corrupt audit anchor", &e))?,
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(unavailable("cannot read audit anchor", &e)),
        };
        let Some(anchor) = anchor else {
            return Ok(());
        };
        let ok = match records.last() {
            None => false,
            // Crash between the record and the anchor: the record is one ahead.
            Some(r) if r.seq == anchor.seq + 1 => true,
            Some(r) => r.seq == anchor.seq && r.hash == anchor.hash,
        };
        if ok {
            Ok(())
        } else {
            Err(AppError::audit_unavailable(
                "audit log is shorter than its head anchor (truncated or removed)",
            ))
        }
    }
    fn write_anchor(&self, record: &AuditRecord) -> std::io::Result<()> {
        let body = serde_json::to_vec(&Anchor {
            seq: record.seq,
            hash: record.hash.clone(),
        })
        .map_err(std::io::Error::other)?;
        atomic_write(&self.dir.join(ANCHOR_FILE), &body)
    }
    fn file_name(index: u64, date: &str) -> String {
        format!("audit-{date}-{index:06}.jsonl")
    }

    fn current_path(&self, state: &State, entry_ts: &str) -> Result<PathBuf, AppError> {
        let existing = audit_files(&self.dir)?
            .into_iter()
            .find(|(i, _)| *i == state.file_index);
        Ok(match existing {
            Some((_, p)) => p,
            None => {
                let date: String = entry_ts
                    .chars()
                    .take(10)
                    .filter(char::is_ascii_digit)
                    .collect();
                self.dir.join(Self::file_name(state.file_index, &date))
            }
        })
    }

    fn append_sync(&self, entry: AuditEntry) -> Result<AuditRecord, AppError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| AppError::audit_unavailable("audit state poisoned"))?;
        let record = AuditRecord::seal(state.last.as_ref(), entry)?;
        let mut line =
            serde_json::to_vec(&record).map_err(|e| unavailable("cannot encode record", &e))?;
        line.push(b'\n');
        let mut path = self.current_path(&state, &record.entry.ts)?;
        let size = fs::metadata(&path).map_or(0, |m| m.len());
        let mut rotated = false;
        if size > 0 && size + line.len() as u64 > self.max_file_bytes {
            state.file_index += 1;
            path = self.current_path(&state, &record.entry.ts)?;
            rotated = true;
        }
        let before = fs::metadata(&path).map_or(0, |m| m.len());
        let written = (|| {
            let mut f = open_private_append(&path)?;
            f.write_all(&line)?;
            f.flush()?;
            f.sync_all()?;
            if rotated || before == 0 {
                sync_dir(&self.dir)?;
            }
            Ok::<(), std::io::Error>(())
        })();
        if let Err(e) = written {
            // Drop a partial line so the next append starts clean.
            if let Ok(f) = OpenOptions::new().write(true).open(&path) {
                let _ = f.set_len(before);
            }
            if rotated {
                state.file_index -= 1;
            }
            return Err(unavailable("cannot write audit record", &e));
        }
        state.last = Some(record.clone());
        // The record is durable. A failed anchor write still fails closed: the caller must not
        // proceed on a log whose anchor is behind.
        self.write_anchor(&record)
            .map_err(|e| unavailable("cannot write audit anchor", &e))?;
        Ok(record)
    }

    fn read_all_sync(&self) -> Result<Vec<AuditRecord>, AppError> {
        let mut all = Vec::new();
        for (_, path) in audit_files(&self.dir)? {
            all.extend(read_records(&path)?.0);
        }
        Ok(all)
    }

    /// Verify the whole chain. `Err(i)` inside `Ok` is the index of the first bad record.
    pub fn verify(&self) -> Result<Result<(), usize>, AppError> {
        Ok(verify_chain(&self.read_all_sync()?))
    }
}

impl AuditSink for FileAuditSink {
    async fn append(&self, entry: AuditEntry) -> Result<AuditRecord, AppError> {
        self.append_sync(entry)
    }

    async fn read_all(&self) -> Result<Vec<AuditRecord>, AppError> {
        self.read_all_sync()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core::domain::audit::{AuditAction, OpClass, Outcome};
    use std::future::Future;

    /// The sink futures never yield, so one poll completes them.
    fn run<F: Future>(f: F) -> F::Output {
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let mut f = std::pin::pin!(f);
        match f.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(v) => v,
            std::task::Poll::Pending => unreachable!("audit futures do not yield"),
        }
    }
    fn entry(n: usize) -> AuditEntry {
        AuditEntry {
            ts: "2026-12-04T10:00:00Z".to_owned(),
            app_version: "0.0.0".to_owned(),
            context: None,
            action: AuditAction::ContextSelected,
            class: OpClass::Inspect,
            targets: vec![format!("t-{n}")],
            session_id: None,
            outcome: Outcome::Success,
            error_kind: None,
            local_port: None,
            remote_host: None,
            exec: None,
            config: None,
        }
    }

    fn dir(name: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("spiceconex-audit-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn append_n(sink: &FileAuditSink, n: usize) {
        for i in 0..n {
            assert!(run(sink.append(entry(i))).is_ok());
        }
    }

    #[test]
    fn audit_verifies_1000() {
        let d = dir("1000");
        let sink = FileAuditSink::open_with_limit(&d, 64 * 1024).unwrap();
        append_n(&sink, 1000);
        assert!(
            audit_files(&d).map(|f| f.len() > 1).unwrap_or(false),
            "rotated at least once"
        );
        assert_eq!(sink.verify(), Ok(Ok(())));
        let reopened = FileAuditSink::open(&d).unwrap();
        assert_eq!(reopened.verify(), Ok(Ok(())));
        assert_eq!(run(reopened.read_all()).map(|r| r.len()), Ok(1000));
    }

    #[test]
    fn tamper_record_500_reports_500() {
        let d = dir("tamper");
        let sink = FileAuditSink::open(&d).unwrap();
        append_n(&sink, 1000);
        let files = audit_files(&d).unwrap_or_default();
        assert_eq!(files.len(), 1);
        let path = &files[0].1;
        let text = fs::read_to_string(path).unwrap_or_default();
        let tampered = text.replace("\"t-500\"", "\"t-xxx\"");
        assert_ne!(text, tampered);
        assert!(fs::write(path, tampered).is_ok());
        assert_eq!(sink.verify(), Ok(Err(500)));
    }

    #[test]
    fn audit_write_failure_is_audit_unavailable() {
        // The audit directory path is a file: open fails closed.
        let d = dir("failopen");
        assert!(fs::create_dir_all(&d).is_ok());
        let blocker = d.join("not-a-dir");
        assert!(fs::write(&blocker, b"x").is_ok());
        let e = FileAuditSink::open(blocker.join("audit")).err();
        assert_eq!(
            e.map(|e| e.kind),
            Some(core::error::ErrorKind::AuditUnavailable)
        );
        // The directory disappears after open: append fails closed and the head is unchanged.
        let live = d.join("live");
        let sink = FileAuditSink::open(&live).unwrap();
        append_n(&sink, 1);
        assert!(fs::remove_dir_all(&live).is_ok());
        assert!(fs::write(&live, b"now a file").is_ok());
        let e = run(sink.append(entry(1))).err();
        assert_eq!(
            e.map(|e| e.kind),
            Some(core::error::ErrorKind::AuditUnavailable)
        );
    }

    #[test]
    fn truncated_tail_detected_at_open() {
        let d = dir("trunc");
        let sink = FileAuditSink::open(&d).unwrap();
        append_n(&sink, 5);
        let path = audit_files(&d).unwrap_or_default().remove(0).1;
        let text = fs::read_to_string(&path).unwrap();
        let kept: Vec<&str> = text.lines().take(3).collect();
        fs::write(&path, format!("{}\n", kept.join("\n"))).unwrap();
        let e = FileAuditSink::open(&d).err();
        assert_eq!(
            e.map(|e| e.kind),
            Some(core::error::ErrorKind::AuditUnavailable)
        );
    }
    #[test]
    fn deleted_files_detected_at_open() {
        let d = dir("deleted");
        let sink = FileAuditSink::open(&d).unwrap();
        append_n(&sink, 2);
        let path = audit_files(&d).unwrap_or_default().remove(0).1;
        fs::remove_file(path).unwrap();
        assert!(FileAuditSink::open(&d).is_err());
    }
    #[test]
    fn tampered_chain_fails_open() {
        let d = dir("tamperopen");
        let sink = FileAuditSink::open(&d).unwrap();
        append_n(&sink, 4);
        let path = audit_files(&d).unwrap_or_default().remove(0).1;
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("\"t-1\"", "\"t-9\"")).unwrap();
        assert!(FileAuditSink::open(&d).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn audit_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("modes");
        let sink = FileAuditSink::open(&d).unwrap();
        append_n(&sink, 1);
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&d), 0o700);
        assert_eq!(mode(&audit_files(&d).unwrap().remove(0).1), 0o600);
        assert_eq!(mode(&d.join(ANCHOR_FILE)), 0o600);
    }
    #[test]
    fn crash_after_10_leaves_10_valid() {
        let d = dir("crash");
        let sink = FileAuditSink::open(&d).unwrap();
        append_n(&sink, 10);
        // Simulated crash: half a record without the newline.
        let path = audit_files(&d).unwrap_or_default().remove(0).1;
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        assert!(f.write_all(b"{\"seq\":10,\"prev_hash\":\"ab").is_ok());
        drop(f);
        let reopened = FileAuditSink::open(&d).unwrap();
        assert_eq!(run(reopened.read_all()).map(|r| r.len()), Ok(10));
        assert_eq!(reopened.verify(), Ok(Ok(())));
        // The chain continues after the repair.
        assert_eq!(run(reopened.append(entry(10))).map(|r| r.seq), Ok(10));
        assert_eq!(reopened.verify(), Ok(Ok(())));
    }
}
