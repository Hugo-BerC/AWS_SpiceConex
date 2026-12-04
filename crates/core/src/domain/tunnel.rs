//! Tunnel spec, port-forward documents and the tunnel state machine (docs/10 sections 4 and 5).
//! `Starting -> Ready -> Ending -> Ended`, or `Starting -> Failed(reason)`.
use super::context::Context;
use super::session::RunId;
use super::validate::{validate_node_id, validate_port, validate_remote_host};
use crate::error::AppError;
use serde::Serialize;
use std::collections::BTreeMap;

/// Text of the plugin line that says a port-forward accepts connections (spike S4).
/// BLOCKED: only the stub prints it; the real text is unverified. Ready also needs a connect probe.
/// `exec::plugin_output::WAITING_LINE` re-exports this constant, so there is one definition.
pub const WAITING_LINE: &str = "Waiting for connections";

/// True when `line` is the plugin's readiness line.
pub fn is_waiting_line(line: &str) -> bool {
    line.contains(WAITING_LINE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TunnelMode {
    /// Forward to a port on the node itself.
    Port,
    /// Forward to a host and port reachable from the node.
    RemoteHost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LocalPort {
    /// The service picks a free port through `PortProbe`.
    Auto,
    Fixed(u16),
}

/// SSM document that carries the tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelDocument {
    PortForward,
    PortForwardToRemoteHost,
}

impl TunnelDocument {
    pub fn name(self) -> &'static str {
        match self {
            Self::PortForward => "AWS-StartPortForwardingSession",
            Self::PortForwardToRemoteHost => "AWS-StartPortForwardingSessionToRemoteHost",
        }
    }
}

/// A validated tunnel definition. Fields are private so every instance passed the validators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TunnelSpec {
    node_id: String,
    mode: TunnelMode,
    remote_host: Option<String>,
    remote_port: u16,
    local_port: LocalPort,
}

impl TunnelSpec {
    /// `local_port` of `None` means Auto. Ports are wide so 0 and 65536 are rejected here.
    pub fn new(
        node_id: &str,
        mode: TunnelMode,
        remote_host: Option<&str>,
        remote_port: u32,
        local_port: Option<u32>,
    ) -> Result<Self, AppError> {
        validate_node_id(node_id)?;
        let remote_port = validate_port(remote_port)?;
        let local_port = match local_port {
            None => LocalPort::Auto,
            Some(p) => LocalPort::Fixed(validate_port(p)?),
        };
        let remote_host = match (mode, remote_host) {
            (TunnelMode::Port, None) => None,
            (TunnelMode::Port, Some(_)) => {
                return Err(AppError::validation(
                    "Remote host is only for remote-host mode",
                ))
            }
            (TunnelMode::RemoteHost, Some(h)) => {
                validate_remote_host(h)?;
                Some(h.to_owned())
            }
            (TunnelMode::RemoteHost, None) => {
                return Err(AppError::validation("Remote host is required"))
            }
        };
        Ok(Self {
            node_id: node_id.to_owned(),
            mode,
            remote_host,
            remote_port,
            local_port,
        })
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }
    pub fn mode(&self) -> TunnelMode {
        self.mode
    }
    pub fn remote_host(&self) -> Option<&str> {
        self.remote_host.as_deref()
    }
    pub fn remote_port(&self) -> u16 {
        self.remote_port
    }
    pub fn local_port(&self) -> LocalPort {
        self.local_port
    }

    pub fn document(&self) -> TunnelDocument {
        match self.mode {
            TunnelMode::Port => TunnelDocument::PortForward,
            TunnelMode::RemoteHost => TunnelDocument::PortForwardToRemoteHost,
        }
    }

    /// `StartSession` parameters. SSM parameters are lists of strings. `local_port` is the
    /// resolved port (the probe's pick when the spec says Auto).
    pub fn parameters(&self, local_port: u16) -> BTreeMap<String, Vec<String>> {
        let mut p = BTreeMap::new();
        p.insert("portNumber".to_owned(), vec![self.remote_port.to_string()]);
        p.insert("localPortNumber".to_owned(), vec![local_port.to_string()]);
        if let Some(h) = &self.remote_host {
            p.insert("host".to_owned(), vec![h.clone()]);
        }
        p
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FailReason {
    /// `StartSession` failed or the plugin could not be spawned.
    Launch,
    /// The plugin exited before the tunnel was Ready.
    EarlyExit,
    /// No Ready within the deadline.
    Timeout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TunnelState {
    Starting,
    Ready,
    Ending,
    Ended,
    Failed(FailReason),
}

impl TunnelState {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Ended | Self::Failed(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelEvent {
    /// Waiting line seen and the connect probe succeeded.
    Ready,
    /// `StartSession` or the spawn failed.
    StartFailed,
    /// No Ready before the deadline.
    TimedOut,
    StopRequested,
    /// The plugin process exited.
    Exited,
}

impl TunnelState {
    pub fn next(self, event: TunnelEvent) -> Result<Self, AppError> {
        use TunnelEvent as E;
        use TunnelState as S;
        match (self, event) {
            (S::Starting, E::Ready) => Ok(S::Ready),
            (S::Starting, E::StartFailed) => Ok(S::Failed(FailReason::Launch)),
            (S::Starting, E::TimedOut) => Ok(S::Failed(FailReason::Timeout)),
            (S::Starting, E::Exited) => Ok(S::Failed(FailReason::EarlyExit)),
            (S::Starting | S::Ready, E::StopRequested) => Ok(S::Ending),
            (S::Ready | S::Ending, E::Exited) => Ok(S::Ended),
            _ => Err(AppError::internal("Illegal tunnel state transition")),
        }
    }
}

/// One registry entry. Holds its own `Context` snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TunnelRecord {
    pub run_id: RunId,
    pub spec: TunnelSpec,
    /// Resolved local port (the probe's pick for Auto).
    pub local_port: u16,
    pub context: Context,
    pub state: TunnelState,
    pub session_id: Option<String>,
}

impl TunnelRecord {
    pub fn new(run_id: RunId, spec: TunnelSpec, local_port: u16, context: Context) -> Self {
        Self {
            run_id,
            spec,
            local_port,
            context,
            state: TunnelState::Starting,
            session_id: None,
        }
    }

    pub fn apply(&mut self, event: TunnelEvent) -> Result<TunnelState, AppError> {
        self.state = self.state.next(event)?;
        Ok(self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::session::tests::ctx;

    const EVENTS: [TunnelEvent; 5] = [
        TunnelEvent::Ready,
        TunnelEvent::StartFailed,
        TunnelEvent::TimedOut,
        TunnelEvent::StopRequested,
        TunnelEvent::Exited,
    ];

    #[test]
    fn exhaustive_sequences_follow_the_edge_list() {
        use TunnelState as S;
        let allowed = |s: S, e: TunnelEvent| -> Option<S> {
            match (s, e) {
                (S::Starting, TunnelEvent::Ready) => Some(S::Ready),
                (S::Starting, TunnelEvent::StartFailed) => Some(S::Failed(FailReason::Launch)),
                (S::Starting, TunnelEvent::TimedOut) => Some(S::Failed(FailReason::Timeout)),
                (S::Starting, TunnelEvent::Exited) => Some(S::Failed(FailReason::EarlyExit)),
                (S::Starting | S::Ready, TunnelEvent::StopRequested) => Some(S::Ending),
                (S::Ready | S::Ending, TunnelEvent::Exited) => Some(S::Ended),
                _ => None,
            }
        };
        let mut seqs: Vec<Vec<TunnelEvent>> = vec![vec![]];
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
        for s in [
            TunnelState::Ended,
            TunnelState::Failed(FailReason::Launch),
            TunnelState::Failed(FailReason::EarlyExit),
            TunnelState::Failed(FailReason::Timeout),
        ] {
            assert!(s.is_terminal());
            for e in EVENTS {
                assert!(s.next(e).is_err());
            }
        }
    }

    #[test]
    fn spec_port_zero_and_65536_rejected() {
        let mk = |r, l| TunnelSpec::new("i-12345678", TunnelMode::Port, None, r, l);
        assert!(mk(0, None).is_err());
        assert!(mk(22, Some(0)).is_err());
        assert!(mk(65_536, None).is_err());
        assert!(mk(22, Some(65_536)).is_err());
        assert!(mk(22, Some(65_535)).is_ok());
    }

    #[test]
    fn spec_host_rules_per_mode() {
        let remote = |h| TunnelSpec::new("i-12345678", TunnelMode::RemoteHost, h, 5432, None);
        assert!(remote(Some("db.internal")).is_ok());
        assert!(remote(None).is_err());
        let long = "a".repeat(254);
        assert!(remote(Some(&long)).is_err());
        assert!(remote(Some("a b")).is_err());
        assert!(TunnelSpec::new("i-12345678", TunnelMode::Port, Some("x"), 22, None).is_err());
        assert!(TunnelSpec::new("bad", TunnelMode::Port, None, 22, None).is_err());
    }

    #[test]
    fn node_port_document_params() {
        let s = TunnelSpec::new("i-12345678", TunnelMode::Port, None, 22, Some(2222))
            .unwrap_or_else(|_| unreachable!("valid spec"));
        assert_eq!(s.document().name(), "AWS-StartPortForwardingSession");
        let p = s.parameters(2222);
        assert_eq!(p.get("portNumber"), Some(&vec!["22".to_owned()]));
        assert_eq!(p.get("localPortNumber"), Some(&vec!["2222".to_owned()]));
        assert!(!p.contains_key("host"));
    }

    #[test]
    fn remote_host_document_params() {
        let s = TunnelSpec::new(
            "mi-0123456789abcdef0",
            TunnelMode::RemoteHost,
            Some("db.internal"),
            5432,
            None,
        )
        .unwrap_or_else(|_| unreachable!("valid spec"));
        assert_eq!(s.local_port(), LocalPort::Auto);
        assert_eq!(
            s.document().name(),
            "AWS-StartPortForwardingSessionToRemoteHost"
        );
        let p = s.parameters(15432);
        assert_eq!(p.get("host"), Some(&vec!["db.internal".to_owned()]));
        assert_eq!(p.get("localPortNumber"), Some(&vec!["15432".to_owned()]));
    }

    #[test]
    fn record_happy_path() {
        let s = TunnelSpec::new("i-12345678", TunnelMode::Port, None, 22, None)
            .unwrap_or_else(|_| unreachable!("valid spec"));
        let mut r = TunnelRecord::new(RunId::from_counter(2), s, 2222, ctx());
        assert_eq!(r.apply(TunnelEvent::Ready).ok(), Some(TunnelState::Ready));
        assert_eq!(
            r.apply(TunnelEvent::StopRequested).ok(),
            Some(TunnelState::Ending)
        );
        assert_eq!(r.apply(TunnelEvent::Exited).ok(), Some(TunnelState::Ended));
        assert!(r.apply(TunnelEvent::Ready).is_err());
    }
}
