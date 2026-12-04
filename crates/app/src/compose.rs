//! Composition of the services over their ports (no Tauri). The Tauri shell (backlog B40) calls
//! `wire` with the real adapters; the smoke tests call it with fakes and the stub plugin.
use core::domain::patterns::ContextPatterns;
use core::ports::{AuditSink, AwsApi, Clock, CredentialSource, PortProbe, ProcessHost};
use core::services::audit::AuditService;
use core::services::context::ContextService;
use core::services::fleet::FleetService;
use core::services::session::SessionService;
use core::services::tunnel::TunnelService;
use std::sync::Arc;

/// The wired services. Every service shares one context, one fleet and one audit service.
pub struct Runtime<A, C, S, K, P: ProcessHost, Q> {
    pub context: Arc<ContextService<A, C, S, K>>,
    pub fleet: Arc<FleetService<A>>,
    pub audit: Arc<AuditService<S, K>>,
    pub sessions: SessionService<A, C, S, K, P>,
    pub tunnels: TunnelService<A, C, S, K, P, Q>,
}

/// Build the services. Adapters are passed in, so `app` stays the only crate that sees them all.
pub fn wire<A, C, S, K, P, Q>(
    aws: Arc<A>,
    creds: Arc<C>,
    sink: Arc<S>,
    clock: Arc<K>,
    host: Arc<P>,
    probe: Arc<Q>,
    patterns: ContextPatterns,
) -> Runtime<A, C, S, K, P, Q>
where
    A: AwsApi,
    C: CredentialSource,
    S: AuditSink,
    K: Clock,
    P: ProcessHost,
    Q: PortProbe,
{
    let audit = Arc::new(AuditService::new(sink, clock.clone()));
    let context = Arc::new(ContextService::new(
        aws.clone(),
        creds,
        audit.clone(),
        clock.clone(),
        patterns,
    ));
    let fleet = Arc::new(FleetService::new(aws.clone()));
    let sessions = SessionService::new(
        context.clone(),
        fleet.clone(),
        aws.clone(),
        audit.clone(),
        clock.clone(),
        host.clone(),
    );
    let tunnels = TunnelService::new(
        context.clone(),
        fleet.clone(),
        aws,
        audit.clone(),
        clock,
        host,
        probe,
    );
    Runtime {
        context,
        fleet,
        audit,
        sessions,
        tunnels,
    }
}
