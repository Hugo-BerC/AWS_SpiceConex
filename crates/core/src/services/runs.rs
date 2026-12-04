//! Pieces shared by `SessionService` and `TunnelService`: confirmation tokens, timing constants
//! and the best-effort termination used on every failure path.
use crate::domain::context::Context;
use crate::error::AppError;
use crate::ports::{AwsApi, Scope};
use crate::services::context::Session;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use time::Duration;

/// After `stop` the plugin gets this long to exit before it is killed (docs/10 section 5).
pub const KILL_GRACE: Duration = Duration::seconds(5);
/// A confirmation that was not answered within this time is void.
pub const CONFIRMATION_TTL: Duration = Duration::minutes(5);
/// Most output events handled per `poll` call and run.
pub const MAX_EVENTS_PER_POLL: usize = 256;

/// Unguessable single-use token: 128 bits from the per-process random hasher keys.
pub(crate) fn new_token(counter: u64) -> String {
    let word = |salt: u64| {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(counter);
        h.write_u64(salt);
        h.finish()
    };
    format!("{:016x}{:016x}", word(1), word(2))
}

/// One `TerminateSession` call, never retried. The error is for the caller to report.
pub(crate) async fn terminate_once<A: AwsApi>(
    aws: &A,
    scope: &Scope<'_>,
    session_id: &str,
) -> Result<(), AppError> {
    aws.terminate_session(scope, session_id).await
}

/// Scope for a later call about a run that started under `ctx`. Refuses when the current
/// context is another account, region or profile, so a call never goes to the wrong account.
pub(crate) fn scope_matches(current: &Session, run: &Context) -> Result<(), AppError> {
    let c = &current.context;
    if c.account_id == run.account_id && c.region == run.region && c.profile == run.profile {
        Ok(())
    } else {
        Err(AppError::context_invalidated(
            "The context changed since this run started",
        ))
    }
}

/// Text for the warning shown when `TerminateSession` did not succeed.
pub(crate) fn may_still_be_open(session_id: &str) -> String {
    format!("Session {session_id} may still be open on AWS")
}
