//! Composition of the services over their ports (no Tauri). The Tauri shell (backlog B40) calls
//! `wire` with the real adapters; the smoke tests call it with fakes and the stub plugin, and
//! `demo::demo_runtime` calls it with fakes only.
use spice_core::domain::patterns::ContextPatterns;
use spice_core::domain::preflight::ConnectGate;
use spice_core::ports::{
    AuditSink, AwsApi, Clock, CredentialSource, PortProbe, ProcessHost, ToolProbe,
};
use spice_core::services::audit::AuditService;
use spice_core::services::automation::AutomationService;
use spice_core::services::containers::ContainerService;
use spice_core::services::context::ContextService;
use spice_core::services::databases::DatabaseService;
use spice_core::services::disks::DiskService;
use spice_core::services::dns::DnsService;
use spice_core::services::dynamodb::DynamoDbService;
use spice_core::services::edge::EdgeService;
use spice_core::services::fleet::FleetService;
use spice_core::services::instance_detail::InstanceDetailService;
use spice_core::services::inventory::InventoryService;
use spice_core::services::metrics::MetricsService;
use spice_core::services::preflight::PreflightService;
use spice_core::services::remote_exec::RemoteExecService;
use spice_core::services::s3::S3Service;
use spice_core::services::session::SessionService;
use spice_core::services::storage::StorageService;
use spice_core::services::tunnel::TunnelService;
use std::sync::Arc;
use store::Settings;
use time::OffsetDateTime;

/// Wall clock for the real composition. Demo mode and tests use `FakeClock` or this one.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
}

/// The wired services. Every service shares one context, one fleet and one audit service.
pub struct Runtime<A, C, S, K, P: ProcessHost, Q, T> {
    pub context: Arc<ContextService<A, C, S, K>>,
    pub fleet: Arc<FleetService<A>>,
    pub audit: Arc<AuditService<S, K>>,
    pub preflight: Arc<PreflightService<T>>,
    pub sessions: SessionService<A, C, S, K, P>,
    pub tunnels: TunnelService<A, C, S, K, P, Q>,
    /// Run Command with execute mode (M8). Execute mode starts off and is never persisted.
    pub remote_exec: Arc<RemoteExecService<A, C, S, K>>,
    /// SSM Automation runbooks (M20, ADR-0018). Shares the execute mode of `remote_exec`.
    pub automation: AutomationService<A, C, S, K>,
    /// Volumes and performance dashboards (M9).
    pub disks: DiskService<A, C, S, K>,
    /// RDS and Aurora listing (M10).
    pub databases: DatabaseService<A, C, S, K>,
    /// EFS and FSx listing (M11).
    pub storage: StorageService<A, C, S, K>,
    /// Route 53 zones, Profiles and Resolver (M12).
    pub dns: DnsService<A, C, S, K>,
    /// One EC2 instance in detail and its Compute Optimizer recommendations.
    pub instance_detail: InstanceDetailService<A, C, S, K>,
    /// CloudFront distributions and ACM certificates.
    pub edge: EdgeService<A, C, S, K>,
    pub metrics: MetricsService<A, C, S, K>,
    pub dynamodb: DynamoDbService<A, C, S, K>,
    pub s3: S3Service<A, C, S, K>,
    /// ECS and EKS (M13).
    pub containers: ContainerService<A, C, S, K>,
    /// AWS Config aggregator inventory, with its own context (ADR-0017).
    pub inventory: InventoryService<A, C, S, K>,
    /// True for the demo composition. The UI shows a banner for it.
    pub demo: bool,
}

/// Build the services. Adapters are passed in, so `app` stays the only crate that sees them all.
/// The preflight gate starts open. Call `runtime.preflight.report()` (blocking) once at start-up
/// so a missing or old tool closes it before the first connect.
#[allow(clippy::too_many_arguments)]
pub fn wire<A, C, S, K, P, Q, T>(
    aws: Arc<A>,
    creds: Arc<C>,
    sink: Arc<S>,
    clock: Arc<K>,
    host: Arc<P>,
    probe: Arc<Q>,
    tools: Arc<T>,
    patterns: ContextPatterns,
) -> Runtime<A, C, S, K, P, Q, T>
where
    A: AwsApi,
    C: CredentialSource,
    S: AuditSink,
    K: Clock,
    P: ProcessHost,
    Q: PortProbe,
    T: ToolProbe,
{
    let gate = ConnectGate::new();
    let audit = Arc::new(AuditService::new(sink, clock.clone()));
    // The inventory context is separate: the aggregator lives in the delegated admin account.
    let inventory = InventoryService::new(
        Arc::new(ContextService::new(
            aws.clone(),
            creds.clone(),
            audit.clone(),
            clock.clone(),
            patterns.clone(),
        )),
        aws.clone(),
    );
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
    )
    .with_gate(gate.clone());
    let remote_exec = Arc::new(RemoteExecService::new(
        context.clone(),
        fleet.clone(),
        aws.clone(),
        audit.clone(),
        clock.clone(),
    ));
    let automation = AutomationService::new(
        context.clone(),
        remote_exec.clone(),
        aws.clone(),
        audit.clone(),
        clock.clone(),
    );
    let disks = DiskService::new(context.clone(), aws.clone(), audit.clone());
    let databases = DatabaseService::new(context.clone(), aws.clone());
    let storage = StorageService::new(context.clone(), aws.clone());
    let dns = DnsService::new(context.clone(), aws.clone());
    let containers = ContainerService::new(context.clone(), aws.clone());
    let instance_detail = InstanceDetailService::new(context.clone(), aws.clone(), clock.clone());
    let edge = EdgeService::new(context.clone(), aws.clone(), clock.clone());
    let metrics = MetricsService::new(context.clone(), aws.clone(), clock.clone());
    let dynamodb = DynamoDbService::new(context.clone(), aws.clone());
    let s3 = S3Service::new(context.clone(), aws.clone());
    let tunnels = TunnelService::new(
        context.clone(),
        fleet.clone(),
        aws,
        audit.clone(),
        clock,
        host,
        probe,
    )
    .with_gate(gate.clone());
    Runtime {
        context,
        fleet,
        audit,
        preflight: Arc::new(PreflightService::new(tools, gate)),
        sessions,
        tunnels,
        remote_exec,
        automation,
        disks,
        databases,
        storage,
        dns,
        containers,
        instance_detail,
        edge,
        metrics,
        dynamodb,
        s3,
        inventory,
        demo: false,
    }
}

/// Production and read-only patterns from loaded settings. Empty lists mean nothing is marked.
pub fn patterns_from_settings(settings: &Settings) -> ContextPatterns {
    ContextPatterns {
        production: settings.production_patterns.clone(),
        read_only: settings.read_only_patterns.clone(),
    }
}
