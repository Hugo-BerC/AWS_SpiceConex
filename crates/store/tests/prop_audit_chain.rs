//! Property tests for the file audit sink: tamper, truncation, head removal, rotation and the
//! head anchor (B36). Real files in a per-case temp directory. No network, no AWS.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use core::domain::audit::{verify_chain, AuditAction, AuditEntry, AuditRecord, OpClass, Outcome};
use core::ports::AuditSink;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use store::FileAuditSink;
#[macro_use]
#[path = "../../core/tests/support/props.rs"]
mod props;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh empty directory. Removed by the guard on drop, also when a case fails.
struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let p =
            std::env::temp_dir().join(format!("spiceconex-prop-audit-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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
        targets: vec![format!("t-{n}-end")],
        session_id: None,
        outcome: Outcome::Success,
        error_kind: None,
        local_port: None,
        remote_host: None,
        exec: None,
        config: None,
    }
}

fn write_log(dir: &Path, n: usize, limit: u64) -> Vec<AuditRecord> {
    let sink = FileAuditSink::open_with_limit(dir, limit).unwrap();
    (0..n)
        .map(|i| run(sink.append(entry(i))).unwrap())
        .collect()
}

/// Audit files sorted by their numeric suffix.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<(u64, PathBuf)> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            let name = p.file_name()?.to_str()?.to_owned();
            let idx = name
                .strip_prefix("audit-")?
                .strip_suffix(".jsonl")?
                .rsplit('-')
                .next()?
                .parse()
                .ok()?;
            Some((idx, p))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, p)| p).collect()
}

fn lines_of(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

props_n! { 24;
    fn prop_rotation_boundary_keeps_chain_continuous(n in 1usize..14, limit in 200u64..4000) {
        let d = TempDir::new();
        let written = write_log(d.path(), n, limit);
        let sink = FileAuditSink::open_with_limit(d.path(), limit).unwrap();
        check_eq!(sink.verify().unwrap(), Ok(()));
        let all = run(sink.read_all()).unwrap();
        check_eq!(&all, &written);
        check_eq!(verify_chain(&all), Ok(()));
        // The chain continues across a reopen and further rotation.
        let next = run(sink.append(entry(n))).unwrap();
        check_eq!(next.seq, n as u64);
        check_eq!(next.prev_hash.as_str(), written[n - 1].hash.as_str());
        check_eq!(sink.verify().unwrap(), Ok(()));
    }

    fn prop_sealed_file_log_verifies_after_reopen(n in 0usize..14, limit in 200u64..4000) {
        let d = TempDir::new();
        write_log(d.path(), n, limit);
        let sink = FileAuditSink::open(d.path()).unwrap();
        check_eq!(sink.verify().unwrap(), Ok(()));
        check_eq!(run(sink.read_all()).unwrap().len(), n);
    }

    fn prop_tampering_a_record_is_detected_at_its_index_and_blocks_reopen(n in 1usize..14, limit in 200u64..4000, at in 0usize..14) {
        let d = TempDir::new();
        write_log(d.path(), n, limit);
        let live = FileAuditSink::open_with_limit(d.path(), limit).unwrap();
        let i = at % n;
        let marker = format!("\"t-{i}-end\"");
        let mut changed = false;
        for f in files(d.path()) {
            let text = fs::read_to_string(&f).unwrap();
            if text.contains(&marker) {
                fs::write(&f, text.replace(&marker, "\"t-forged\"")).unwrap();
                changed = true;
            }
        }
        check!(changed);
        check_eq!(live.verify().unwrap(), Err(i));
        let reader = FileAuditSink::open_with_limit(d.path(), limit);
        // Fail closed: the sink refuses to open a log whose chain is broken.
        check!(reader.is_err());
    }

    fn prop_dropping_head_records_is_detected_by_file_sink_verify(n in 2usize..14, drop_lines in 1usize..6) {
        let d = TempDir::new();
        // One file: remove the first lines of it.
        write_log(d.path(), n, u64::MAX);
        let f = files(d.path()).remove(0);
        let lines = lines_of(&f);
        let k = drop_lines.min(lines.len() - 1);
        fs::write(&f, format!("{}\n", lines[k..].join("\n"))).unwrap();
        check!(FileAuditSink::open(d.path()).is_err());
    }

    fn prop_dropping_the_first_files_is_detected(n in 3usize..14, limit in 200u64..600) {
        let d = TempDir::new();
        write_log(d.path(), n, limit);
        let fs_list = files(d.path());
        check!(fs_list.len() >= 2);
        fs::remove_file(&fs_list[0]).unwrap();
        check!(FileAuditSink::open_with_limit(d.path(), limit).is_err());
    }

    fn prop_deleting_a_middle_record_is_detected_on_open(n in 3usize..14, at in 0usize..14) {
        let d = TempDir::new();
        write_log(d.path(), n, u64::MAX);
        let f = files(d.path()).remove(0);
        let mut lines = lines_of(&f);
        lines.remove(at % (n - 1));
        fs::write(&f, format!("{}\n", lines.join("\n"))).unwrap();
        check!(FileAuditSink::open(d.path()).is_err());
    }

    fn prop_truncating_tail_is_detected_via_anchor(n in 1usize..14, limit in 200u64..1500, cut in 1u64..4000) {
        let d = TempDir::new();
        write_log(d.path(), n, limit);
        // Cut `cut` bytes off the end of the log, across file boundaries, removing emptied files.
        let mut left = cut;
        for f in files(d.path()).into_iter().rev() {
            if left == 0 {
                break;
            }
            let len = fs::metadata(&f).unwrap().len();
            if left >= len {
                fs::remove_file(&f).unwrap();
                left -= len;
            } else {
                let h = fs::OpenOptions::new().write(true).open(&f).unwrap();
                h.set_len(len - left).unwrap();
                left = 0;
            }
        }
        check!(FileAuditSink::open_with_limit(d.path(), limit).is_err());
    }

    fn prop_removing_the_last_whole_record_is_detected(n in 1usize..14) {
        let d = TempDir::new();
        write_log(d.path(), n, u64::MAX);
        let f = files(d.path()).remove(0);
        let lines = lines_of(&f);
        let kept = &lines[..lines.len() - 1];
        fs::write(&f, if kept.is_empty() { String::new() } else { format!("{}\n", kept.join("\n")) }).unwrap();
        check!(FileAuditSink::open(d.path()).is_err());
    }
}

/// Crash between the record and the anchor: the log is one record ahead of `audit.head`.
#[test]
fn fixed_anchor_one_ahead_after_crash_is_accepted() {
    let d = TempDir::new();
    let written = write_log(d.path(), 5, u64::MAX);
    let prev = &written[3];
    let anchor = format!(r#"{{"seq":{},"hash":"{}"}}"#, prev.seq, prev.hash);
    fs::write(d.path().join("audit.head"), anchor).unwrap();
    let sink = FileAuditSink::open(d.path()).unwrap();
    assert_eq!(sink.verify().unwrap(), Ok(()));
    assert_eq!(run(sink.read_all()).unwrap().len(), 5);
}

/// Two records ahead of the anchor cannot come from a crash and is refused.
#[test]
fn fixed_anchor_two_behind_is_refused() {
    let d = TempDir::new();
    let written = write_log(d.path(), 5, u64::MAX);
    let prev = &written[2];
    let anchor = format!(r#"{{"seq":{},"hash":"{}"}}"#, prev.seq, prev.hash);
    fs::write(d.path().join("audit.head"), anchor).unwrap();
    assert!(FileAuditSink::open(d.path()).is_err());
}

/// Known limit (ADR-0010): the log is evidence, not tamper-proof. Someone who rewrites every
/// record, re-chains them and rewrites `audit.head` is not detected. Pinned so the claim in the
/// UI help stays honest.
#[test]
fn documented_limit_full_rewrite_with_anchor_is_not_detected() {
    let d = TempDir::new();
    write_log(d.path(), 6, u64::MAX);
    let mut forged: Vec<AuditRecord> = Vec::new();
    for i in 0..6 {
        let mut e = entry(i);
        if i == 3 {
            e.targets = vec!["rewritten".to_owned()];
        }
        let r = AuditRecord::seal(forged.last(), e).unwrap();
        forged.push(r);
    }
    let f = files(d.path()).remove(0);
    let body: String = forged
        .iter()
        .map(|r| format!("{}\n", serde_json::to_string(r).unwrap()))
        .collect();
    fs::write(&f, body).unwrap();
    let last = forged.last().unwrap();
    fs::write(
        d.path().join("audit.head"),
        format!(r#"{{"seq":{},"hash":"{}"}}"#, last.seq, last.hash),
    )
    .unwrap();
    let sink = FileAuditSink::open(d.path()).unwrap();
    assert_eq!(sink.verify().unwrap(), Ok(()));
    assert_eq!(
        run(sink.read_all()).unwrap()[3].entry.targets,
        vec!["rewritten".to_owned()]
    );
}
