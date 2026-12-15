//! Property tests for the pure audit hash chain: `AuditRecord::seal` and `verify_chain`.
//! File-level truncation and anchor checks are in `crates/store/tests/prop_audit_chain.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use core::domain::audit::{
    compute_hash, verify_chain, AuditAction, AuditContext, AuditEntry, AuditRecord, OpClass,
    Outcome,
};
use core::error::ErrorKind;
use proptest::prelude::*;
#[macro_use]
#[path = "support/props.rs"]
mod props;

const ACTIONS: [AuditAction; 10] = [
    AuditAction::ContextSelected,
    AuditAction::SignIn,
    AuditAction::SessionStart,
    AuditAction::SessionEnd,
    AuditAction::TunnelStart,
    AuditAction::TunnelReady,
    AuditAction::TunnelEnd,
    AuditAction::Terminate,
    AuditAction::SettingsChanged,
    AuditAction::AuditVerify,
];
const CLASSES: [OpClass; 3] = [OpClass::Inspect, OpClass::Access, OpClass::Local];
const OUTCOMES: [Outcome; 4] = [
    Outcome::Intent,
    Outcome::Success,
    Outcome::Failure,
    Outcome::Cancelled,
];

fn entry() -> impl Strategy<Value = AuditEntry> {
    (
        "[0-9TZ:-]{0,20}",
        "[0-9.]{1,8}",
        proptest::option::of((
            "[a-z]{1,8}",
            "[0-9]{12}",
            "[a-z0-9-]{9,14}",
            "[a-zA-Z0-9:/-]{1,40}",
        )),
        proptest::sample::select(ACTIONS.to_vec()),
        proptest::sample::select(CLASSES.to_vec()),
        proptest::collection::vec(".{0,16}", 0..4),
        proptest::option::of("[a-zA-Z0-9-]{1,30}"),
        proptest::sample::select(OUTCOMES.to_vec()),
        proptest::option::of(proptest::sample::select(vec![
            ErrorKind::Network,
            ErrorKind::AccessDenied,
            ErrorKind::Validation,
        ])),
        proptest::option::of(any::<u16>()),
        proptest::option::of("[a-z0-9.-]{1,30}"),
    )
        .prop_map(
            |(
                ts,
                app_version,
                ctx,
                action,
                class,
                targets,
                session_id,
                outcome,
                error_kind,
                local_port,
                remote_host,
            )| {
                AuditEntry {
                    ts,
                    app_version,
                    context: ctx.map(
                        |(profile, account_id, region, principal_arn)| AuditContext {
                            profile,
                            account_id,
                            region,
                            principal_arn,
                        },
                    ),
                    action,
                    class,
                    targets,
                    session_id,
                    outcome,
                    error_kind,
                    local_port,
                    remote_host,
                    exec: None,
                    config: None,
                }
            },
        )
}

fn chain(entries: Vec<AuditEntry>) -> Vec<AuditRecord> {
    let mut v: Vec<AuditRecord> = Vec::new();
    for e in entries {
        let r = AuditRecord::seal(v.last(), e).unwrap();
        v.push(r);
    }
    v
}

const FIELD_COUNT: usize = 14;

/// Change exactly one field so the value differs from the original. No hash is recomputed.
fn mutate(r: &mut AuditRecord, field: usize) {
    match field {
        0 => r.seq += 1,
        1 => r.prev_hash.push('x'),
        2 => r.hash.push('x'),
        3 => r.entry.ts.push('x'),
        4 => r.entry.app_version.push('x'),
        5 => {
            r.entry.context = match r.entry.context.take() {
                None => Some(AuditContext {
                    profile: "p".into(),
                    account_id: "1".into(),
                    region: "r".into(),
                    principal_arn: "a".into(),
                }),
                Some(_) => None,
            }
        }
        6 => {
            r.entry.action = if r.entry.action == AuditAction::SignIn {
                AuditAction::Terminate
            } else {
                AuditAction::SignIn
            }
        }
        7 => {
            r.entry.class = if r.entry.class == OpClass::Local {
                OpClass::Access
            } else {
                OpClass::Local
            }
        }
        8 => r.entry.targets.push("extra".into()),
        9 => {
            r.entry.session_id = match r.entry.session_id.take() {
                None => Some("s".into()),
                Some(_) => None,
            }
        }
        10 => {
            r.entry.outcome = if r.entry.outcome == Outcome::Success {
                Outcome::Failure
            } else {
                Outcome::Success
            }
        }
        11 => {
            r.entry.error_kind = match r.entry.error_kind.take() {
                None => Some(ErrorKind::Network),
                Some(_) => None,
            }
        }
        12 => {
            r.entry.local_port = match r.entry.local_port.take() {
                None => Some(1),
                Some(_) => None,
            }
        }
        _ => {
            r.entry.remote_host = match r.entry.remote_host.take() {
                None => Some("h".into()),
                Some(_) => None,
            }
        }
    }
}

props! {
    fn prop_sealed_chain_of_any_entries_verifies(entries in proptest::collection::vec(entry(), 0..30)) {
        let c = chain(entries);
        check_eq!(verify_chain(&c), Ok(()));
        for (i, r) in c.iter().enumerate() {
            check_eq!(r.seq, i as u64);
        }
    }

    fn prop_any_single_field_change_is_detected_at_that_index(
        entries in proptest::collection::vec(entry(), 1..20),
        at in 0usize..20,
        field in 0usize..FIELD_COUNT,
    ) {
        let mut c = chain(entries);
        let i = at % c.len();
        mutate(&mut c[i], field);
        check_eq!(verify_chain(&c), Err(i));
    }

    /// An attacker who also recomputes the record's own hash is caught at the next record, because
    /// that record's `prev_hash` no longer matches. For the last record only the head anchor
    /// (store crate) can notice; the pure chain accepts it. Documented limit, pinned here.
    fn prop_rehashed_tamper_is_detected_by_the_following_record(
        entries in proptest::collection::vec(entry(), 1..20),
        at in 0usize..20,
        field in 3usize..FIELD_COUNT,
    ) {
        let mut c = chain(entries);
        let n = c.len();
        let i = at % n;
        mutate(&mut c[i], field);
        c[i].hash = compute_hash(&c[i].prev_hash, c[i].seq, &c[i].entry).unwrap();
        if i + 1 < n {
            check_eq!(verify_chain(&c), Err(i + 1));
        } else {
            check_eq!(verify_chain(&c), Ok(()));
        }
    }

    fn prop_deleting_a_middle_record_is_detected(entries in proptest::collection::vec(entry(), 2..20), at in 0usize..20) {
        let mut c = chain(entries);
        let k = at % (c.len() - 1);
        c.remove(k);
        check_eq!(verify_chain(&c), Err(k));
    }

    fn prop_deleting_head_records_is_detected(entries in proptest::collection::vec(entry(), 2..20), k in 1usize..19) {
        let mut c = chain(entries);
        let k = k.min(c.len() - 1);
        c.drain(..k);
        check_eq!(verify_chain(&c), Err(0));
    }

    fn prop_reordering_is_detected(entries in proptest::collection::vec(entry(), 2..20), a in 0usize..20, b in 0usize..20) {
        let mut c = chain(entries);
        let n = c.len();
        let (i, j) = (a % n, b % n);
        prop_assume_distinct(i, j)?;
        let (lo, hi) = (i.min(j), i.max(j));
        c.swap(lo, hi);
        check_eq!(verify_chain(&c), Err(lo));
    }

    fn prop_inserting_a_forged_record_is_detected(entries in proptest::collection::vec(entry(), 1..20), forged in entry(), at in 0usize..20) {
        let mut c = chain(entries);
        let k = at % (c.len() + 1);
        // Sealed on its own, as an attacker with the log but not a rewritten tail would do.
        let rec = AuditRecord::seal(if k == 0 { None } else { Some(&c[k - 1]) }, forged).unwrap();
        c.insert(k, rec);
        if k + 1 < c.len() {
            check_eq!(verify_chain(&c), Err(k + 1));
        } else {
            // Appending a validly chained record at the end is a legal append.
            check_eq!(verify_chain(&c), Ok(()));
        }
    }

    fn prop_seal_is_deterministic_and_depends_on_every_input(e in entry(), seq_prev in entry()) {
        let prev = AuditRecord::seal(None, seq_prev).unwrap();
        let a = AuditRecord::seal(Some(&prev), e.clone()).unwrap();
        let b = AuditRecord::seal(Some(&prev), e.clone()).unwrap();
        check_eq!(&a, &b);
        let genesis = AuditRecord::seal(None, e).unwrap();
        check!(genesis.hash != a.hash);
    }
}

fn prop_assume_distinct(i: usize, j: usize) -> Result<(), proptest::test_runner::TestCaseError> {
    if i == j {
        Err(proptest::test_runner::TestCaseError::reject("same index"))
    } else {
        Ok(())
    }
}
