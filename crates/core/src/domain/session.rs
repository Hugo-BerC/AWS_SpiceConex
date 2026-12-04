//! Session registry entry and its state machine (docs/10 section 4).
//! `Starting -> Active -> Ending -> Ended`, or `Starting -> Failed`.
use super::context::Context;
use super::validate::validate_node_id;
use crate::error::AppError;
use serde::Serialize;
use std::fmt;

/// App-generated identifier of a session or tunnel run.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct RunId(String);

impl RunId {
    /// Build from a monotonic counter owned by the registry.
    pub fn from_counter(n: u64) -> Self {
        Self(format!("run-{n}"))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SessionState {
    Starting,
    Active,
    Ending,
    Ended,
    Failed,
}

impl SessionState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Ended | Self::Failed)
    }
}

/// Events that drive the state machine. Only service code produces them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    /// `StartSession` succeeded and the plugin was spawned.
    Started,
    /// `StartSession` or the spawn failed.
    StartFailed,
    /// The user or the app asked to stop.
    StopRequested,
    /// The plugin process exited.
    Exited,
}

impl SessionState {
    /// Next state, or `Err` for an illegal transition.
    pub fn next(self, event: SessionEvent) -> Result<Self, AppError> {
        use SessionEvent as E;
        use SessionState as S;
        match (self, event) {
            (S::Starting, E::Started) => Ok(S::Active),
            (S::Starting, E::StartFailed) => Ok(S::Failed),
            (S::Starting | S::Active, E::StopRequested) => Ok(S::Ending),
            (S::Active | S::Ending, E::Exited) => Ok(S::Ended),
            _ => Err(AppError::internal("Illegal session state transition")),
        }
    }
}

/// One registry entry. Holds its own `Context` snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionRecord {
    pub run_id: RunId,
    pub node_id: String,
    pub context: Context,
    pub state: SessionState,
    /// AWS session ID, known after `StartSession` succeeded.
    pub session_id: Option<String>,
}

impl SessionRecord {
    pub fn new(run_id: RunId, node_id: &str, context: Context) -> Result<Self, AppError> {
        validate_node_id(node_id)?;
        Ok(Self {
            run_id,
            node_id: node_id.to_owned(),
            context,
            state: SessionState::Starting,
            session_id: None,
        })
    }

    pub fn apply(&mut self, event: SessionEvent) -> Result<SessionState, AppError> {
        self.state = self.state.next(event)?;
        Ok(self.state)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::domain::context::Generation;
    use crate::domain::region::{ProfileName, Region};

    pub(crate) fn ctx() -> Context {
        Context {
            profile: ProfileName::from_discovered("dev", &["dev".to_owned()])
                .unwrap_or_else(|_| unreachable!("profile is in the list")),
            region: Region::parse("us-east-1").unwrap_or_else(|_| unreachable!("valid region")),
            account_id: "123456789012".to_owned(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
            generation: Generation(1),
            production: false,
            read_only: false,
            matched_pattern: None,
        }
    }

    const EVENTS: [SessionEvent; 4] = [
        SessionEvent::Started,
        SessionEvent::StartFailed,
        SessionEvent::StopRequested,
        SessionEvent::Exited,
    ];

    /// Every event sequence up to length 5, against the allowed edge list.
    #[test]
    fn exhaustive_sequences_follow_the_edge_list() {
        use SessionState as S;
        let allowed = |s: S, e: SessionEvent| -> Option<S> {
            match (s, e) {
                (S::Starting, SessionEvent::Started) => Some(S::Active),
                (S::Starting, SessionEvent::StartFailed) => Some(S::Failed),
                (S::Starting, SessionEvent::StopRequested) => Some(S::Ending),
                (S::Active, SessionEvent::StopRequested) => Some(S::Ending),
                (S::Active, SessionEvent::Exited) => Some(S::Ended),
                (S::Ending, SessionEvent::Exited) => Some(S::Ended),
                _ => None,
            }
        };
        let mut seqs: Vec<Vec<SessionEvent>> = vec![vec![]];
        for _ in 0..5 {
            let mut next = Vec::new();
            for s in &seqs {
                for e in EVENTS {
                    let mut n = s.clone();
                    n.push(e);
                    next.push(n);
                }
            }
            for s in &next {
                let mut state = S::Starting;
                for e in s {
                    match (allowed(state, *e), state.next(*e)) {
                        (Some(exp), Ok(got)) => {
                            assert_eq!(exp, got);
                            state = got;
                        }
                        (None, Err(_)) => break,
                        other => panic!("mismatch {other:?} at {state:?} {e:?}"),
                    }
                }
            }
            seqs = next;
        }
    }

    #[test]
    fn terminal_states_accept_nothing() {
        for s in [SessionState::Ended, SessionState::Failed] {
            assert!(s.is_terminal());
            for e in EVENTS {
                assert!(s.next(e).is_err());
            }
        }
    }

    #[test]
    fn record_follows_happy_path() {
        let mut r = SessionRecord::new(RunId::from_counter(1), "i-12345678", ctx())
            .unwrap_or_else(|_| unreachable!("valid node"));
        assert_eq!(r.state, SessionState::Starting);
        assert_eq!(
            r.apply(SessionEvent::Started).ok(),
            Some(SessionState::Active)
        );
        assert_eq!(
            r.apply(SessionEvent::StopRequested).ok(),
            Some(SessionState::Ending)
        );
        assert_eq!(
            r.apply(SessionEvent::Exited).ok(),
            Some(SessionState::Ended)
        );
        assert!(r.apply(SessionEvent::Started).is_err());
        assert_eq!(r.state, SessionState::Ended);
    }

    #[test]
    fn record_rejects_bad_node() {
        assert!(SessionRecord::new(RunId::from_counter(1), "nope", ctx()).is_err());
    }
}
