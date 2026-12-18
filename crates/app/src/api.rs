//! The command logic behind the Tauri handlers (docs/10 section 6). Each method validates its
//! input at the trust boundary, calls one service and maps the result to a display struct.
//! The handlers in `commands.rs` only forward to these methods, and the tests in
//! `tests/commands.rs` call them directly with the demo runtime, so the tests exercise the same
//! functions the UI reaches.
use crate::automation_dto::{
    AutomationDocDto, AutomationDocListDto, AutomationExecutionDto, AutomationExecutionListDto,
    AutomationListRequest, AutomationPlanDto, AutomationPlanRequest, AutomationStartDto,
};
use crate::compose::Runtime;
use crate::connectivity_dto::{ConnectivityPlanRequest, ConnectivityResultDto};
use crate::container_dto::{
    EcsClusterListDto, EcsServiceListDto, EcsTaskListDto, EksClusterListDto, EksDetailDto,
};
use crate::data_store_dto::{
    BucketDetailDto, BucketListDto, DynamoTableDetailDto, DynamoTableListDto,
};
use crate::database_dto::DatabasesDto;
use crate::disk_dto::{
    DashboardDto, DiskAnalysisDto, EbsVolumeListDto, VolumeDto, VolumeSizingListDto,
};
use crate::dns_dto::{DnsRegionalDto, DnsZoneDetailDto, DnsZoneListDto};
use crate::dto::{
    base64, AppErrorDto, AuditVerifyDto, ConfirmationPromptDto, ConfirmationRequiredDto,
    ContextDto, DiagnosisDto, DiagnosticsDto, FavouriteDto, FleetDto, OpenResultDto, PreflightDto,
    ProfileListDto, RunDto, SettingsDto, SettingsInput, TerminalDataEvent, TunnelRequest,
    TunnelTestDto,
};
use crate::edge_dto::{CertificateDto, CertificateListDto, DistributionListDto};
use crate::exec_dto::{
    CommandRunDto, DocumentPlanRequest, ExecModeDto, OutputDto, PatchPlanRequest, PlanDto,
    PlanRequest,
};
use crate::history_dto::{HistoryDetailDto, HistoryOutputDto, HistoryPageDto, HistoryRequest};
use crate::instance_dto::{DashboardPreviewDto, InstanceDetailDto, RecommendationsDto};
use crate::inventory_dto::{
    InventoryAggregatorDto, InventoryAggregatorListDto, InventoryCountListDto, InventoryItemDto,
    InventoryListingDto, InventoryRunRequest,
};
use crate::metrics_dto::{MetricsDto, MetricsRequest};
use crate::storage_dto::{StorageDetailDto, StorageListDto};
use spice_core::domain::audit::{AuditAction, OpClass, Outcome};
use spice_core::domain::automation::{
    validate_document_name, validate_execution_id, validate_page_token, validate_search,
    validate_status_filter, validate_version_choice, DocOwner, MAX_JSON_CHARS,
    MAX_PARAMETERS as MAX_AUTOMATION_PARAMETERS,
};
use spice_core::domain::connectivity::ConnectivityRows;
use spice_core::domain::disk::{
    bulk_dashboard_name, dashboard_name, is_volume_id, validate_instance_id, MAX_DASHBOARD_VOLUMES,
};
use spice_core::domain::disk_perf::{analyze_csv, MAX_CSV_BYTES};
use spice_core::domain::instance_detail::Section;
use spice_core::domain::inventory::{
    validate_account_id, validate_aggregator_name, validate_resource_type, CountFilter, CountGroup,
    QuerySpec,
};
use spice_core::domain::remote_exec::{
    validate_commands, validate_exec_targets, DocumentKey, PatchParams, PlanId, MAX_CONCURRENCY,
    MAX_TARGETS, MAX_TIMEOUT_SECONDS, MIN_TIMEOUT_SECONDS,
};
use spice_core::domain::session::RunId;
use spice_core::domain::storage::{StorageService, FSX_TYPES};
use spice_core::domain::tunnel::{TunnelMode, TunnelSpec, TunnelState};
use spice_core::domain::validate::{
    validate_node_id, validate_node_ids, validate_reason, MAX_FAVOURITES,
};
use spice_core::error::AppError;
use spice_core::ports::{
    AuditSink, AwsApi, Clock, CredentialSource, PortProbe, ProcessHost, ToolProbe,
};
use spice_core::services::audit::AuditRequest;
use spice_core::services::automation::AutomationPlanInput;
use spice_core::services::remote_exec::{
    validate_command_id, ConnectivityPlanInput, DocumentPlanInput, HistoryFilter, PatchPlanInput,
    PlanInput,
};
use spice_core::services::session::{OpenSessions, MAX_INPUT_BYTES, MAX_TERMINAL_DIMENSION};
use spice_core::services::tunnel::OpenTunnel;
use std::sync::{Mutex, MutexGuard};
use store::{FileFavouritesStore, FileSettingsStore, Settings};
use tokio_util::sync::CancellationToken;

pub type ApiResult<T> = Result<T, AppErrorDto>;

/// Run id the UI uses to cancel a sign-in that is waiting for the browser.
pub const SIGN_IN_RUN_ID: &str = "sign-in";

const MAX_PATTERNS: usize = 50;
const MAX_GROUPS: usize = 20;
/// A node ID is at most 20 characters ("mi-" plus 17). Longer input is refused before the pattern check.
const MAX_DIAGNOSE_ID_CHARS: usize = 20;
const MAX_PATTERN_LEN: usize = 128;
const MAX_PATH_LEN: usize = 1024;

/// What one poll of the registries found.
#[derive(Debug, Default)]
pub struct Tick {
    /// The full run list, only when it changed since the last tick.
    pub runs: Option<Vec<RunDto>>,
    pub terminal: Vec<TerminalDataEvent>,
    pub warnings: Vec<String>,
}

pub struct Api<A, C, S, K, P: ProcessHost, Q, T> {
    pub rt: Runtime<A, C, S, K, P, Q, T>,
    settings: Mutex<Settings>,
    settings_store: FileSettingsStore,
    favourites: FileFavouritesStore,
    startup_warnings: Mutex<Vec<String>>,
    sign_in: Mutex<Option<CancellationToken>>,
    last_runs: Mutex<Option<Vec<RunDto>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn bad(text: &str) -> AppErrorDto {
    AppError::validation(text).into()
}

/// Limits of a Run Command plan, shared by the custom form and the presets.
fn check_limit_fields(
    max_concurrency: Option<u32>,
    max_errors: Option<u32>,
    timeout_seconds: Option<u32>,
) -> ApiResult<()> {
    if max_concurrency.is_some_and(|n| !(1..=MAX_CONCURRENCY).contains(&n)) {
        return Err(bad("Concurrency must be between 1 and 50"));
    }
    if max_errors.is_some_and(|n| usize::try_from(n).map_or(true, |n| n > MAX_TARGETS)) {
        return Err(bad("Max errors cannot exceed the number of targets"));
    }
    if timeout_seconds.is_some_and(|n| !(MIN_TIMEOUT_SECONDS..=MAX_TIMEOUT_SECONDS).contains(&n)) {
        return Err(bad(
            "Delivery timeout must be between 30 and 2592000 seconds",
        ));
    }
    Ok(())
}

fn check_instance_id(id: &str) -> ApiResult<()> {
    if id.chars().count() > MAX_DIAGNOSE_ID_CHARS {
        return Err(bad("Invalid instance ID"));
    }
    validate_instance_id(id)?;
    Ok(())
}
/// Hosted zone IDs are 1 to 32 upper-case letters or digits.
fn check_zone_id(id: &str) -> ApiResult<()> {
    if (1..=32).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        Ok(())
    } else {
        Err(bad("Invalid hosted zone ID"))
    }
}
/// ECS cluster and service names: 1 to 255 letters, digits, hyphens and underscores.
fn check_ecs_name(name: &str, what: &str) -> ApiResult<()> {
    if (1..=255).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(())
    } else {
        Err(bad(&format!("Invalid {what} name")))
    }
}
/// EKS cluster names: 1 to 100 characters, a letter or digit first, then letters, digits,
/// hyphens and underscores.
fn check_eks_name(name: &str) -> ApiResult<()> {
    let mut chars = name.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    if first_ok
        && name.len() <= 100
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(())
    } else {
        Err(bad("Invalid cluster name"))
    }
}
/// `fs-` plus 1 to 17 letters or digits (EFS and FSx share the prefix).
fn check_fs_id(id: &str) -> ApiResult<()> {
    let body = id.strip_prefix("fs-").unwrap_or("");
    if (1..=17).contains(&body.len()) && body.chars().all(|c| c.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        Err(bad("Invalid file system ID"))
    }
}
fn check_volume_selection(volume_ids: &[String]) -> Result<(), AppErrorDto> {
    if volume_ids.is_empty()
        || volume_ids.len() > MAX_DASHBOARD_VOLUMES
        || !volume_ids.iter().all(|v| is_volume_id(v))
    {
        return Err(bad("Select 1 to 20 EBS volumes"));
    }
    Ok(())
}
/// The label and part of a bulk dashboard name. Both or neither: the domain checks the words.
fn bulk_label(label: Option<&str>, part: Option<u32>) -> Result<Option<(&str, u32)>, AppErrorDto> {
    match (label, part) {
        (None, None) => Ok(None),
        (Some(l), Some(n)) => {
            bulk_dashboard_name(l, n)?;
            Ok(Some((l, n)))
        }
        _ => Err(bad("A dashboard label needs a part number")),
    }
}
fn has_control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

/// Which registry a run belongs to. Session and tunnel counters both start at 1, so the UI sees
/// ids with a prefix: `s-run-3` or `t-run-3`.
enum Target {
    Session(RunId),
    Tunnel(RunId),
}

fn session_run(id: &RunId) -> String {
    format!("s-{}", id.as_str())
}

fn tunnel_run(id: &RunId) -> String {
    format!("t-{}", id.as_str())
}

fn parse_run(text: &str) -> Result<Target, AppErrorDto> {
    let invalid = || bad("Unknown run");
    let (is_session, rest) = if let Some(r) = text.strip_prefix("s-run-") {
        (true, r)
    } else if let Some(r) = text.strip_prefix("t-run-") {
        (false, r)
    } else {
        return Err(invalid());
    };
    if rest.is_empty() || rest.len() > 18 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid());
    }
    let n: u64 = rest.parse().map_err(|_| invalid())?;
    let id = RunId::from_counter(n);
    Ok(if is_session {
        Target::Session(id)
    } else {
        Target::Tunnel(id)
    })
}

impl<A, C, S, K, P, Q, T> Api<A, C, S, K, P, Q, T>
where
    A: AwsApi,
    C: CredentialSource,
    S: AuditSink,
    K: Clock,
    P: ProcessHost,
    Q: PortProbe,
    T: ToolProbe + 'static,
{
    pub fn new(
        rt: Runtime<A, C, S, K, P, Q, T>,
        settings: Settings,
        settings_store: FileSettingsStore,
        favourites: FileFavouritesStore,
        startup_warnings: Vec<String>,
    ) -> Self {
        Self {
            rt,
            settings: Mutex::new(settings),
            settings_store,
            favourites,
            startup_warnings: Mutex::new(
                startup_warnings
                    .iter()
                    .map(|w| spice_core::redact::redact(w))
                    .collect(),
            ),
            sign_in: Mutex::new(None),
            last_runs: Mutex::new(None),
        }
    }

    pub fn is_demo(&self) -> bool {
        self.rt.demo
    }

    pub async fn list_profiles(&self) -> ApiResult<ProfileListDto> {
        let report = match self.rt.context.profile_report().await {
            Ok(r) => r,
            Err(e) => {
                spice_core::applog::error(
                    "profiles",
                    &format!(
                        "list_profiles failed: {}; detail: {}",
                        e.user_message, e.detail_redacted
                    ),
                );
                return Err(e.into());
            }
        };
        spice_core::applog::info(
            "profiles",
            &format!(
                "list_profiles answered {} profile(s); config file {} ({})",
                report.profiles.len(),
                report.path.as_deref().unwrap_or("unknown"),
                ProfileListDto::from(&report).file_state
            ),
        );
        Ok(ProfileListDto::from(&report))
    }

    /// The profile's configured region (`aws configure get region`), `None` when unset. The UI
    /// preselects it in the Region dropdown.
    pub async fn profile_region(&self, profile: &str) -> ApiResult<Option<String>> {
        if profile.is_empty() || profile.len() > 128 || has_control(profile) {
            return Err(bad("Invalid profile"));
        }
        Ok(self.rt.context.profile_region(profile).await)
    }

    /// CLI path, version, `aws configure list` and the last runs, for the Diagnostics panel.
    pub async fn get_diagnostics(&self, profile: &str) -> ApiResult<DiagnosticsDto> {
        if profile.is_empty() || profile.len() > 128 || has_control(profile) {
            return Err(bad("Invalid profile"));
        }
        let d = self.rt.context.diagnostics(profile).await;
        Ok(DiagnosticsDto::from(&d))
    }

    /// The context the backend holds now, for the `context_changed` event.
    pub fn current_context(&self) -> Option<ContextDto> {
        self.rt
            .context
            .current()
            .map(|c| ContextDto::new(&c, self.rt.demo))
    }

    pub async fn select_context(&self, profile: &str, region: &str) -> ApiResult<ContextDto> {
        if profile.is_empty() || profile.len() > 128 || has_control(profile) {
            return Err(bad("Invalid profile"));
        }
        // A new context clears the UI, which then needs the run list again.
        *lock(&self.last_runs) = None;
        let ctx = self.rt.context.select_context(profile, region).await?;
        Ok(ContextDto::new(&ctx, self.rt.demo))
    }

    pub async fn sign_in(&self, profile: &str) -> ApiResult<()> {
        if profile.is_empty() || profile.len() > 128 || has_control(profile) {
            return Err(bad("Invalid profile"));
        }
        let token = CancellationToken::new();
        {
            let mut slot = lock(&self.sign_in);
            if slot.is_some() {
                return Err(bad("A sign-in is already running"));
            }
            *slot = Some(token.clone());
        }
        let result = self.rt.context.sign_in(profile, &token).await;
        *lock(&self.sign_in) = None;
        result.map_err(AppErrorDto::from)
    }

    /// `refresh` false returns the loaded fleet of the current context when there is one.
    /// `None` means the context changed during the load and the result was dropped.
    pub async fn load_fleet(&self, refresh: bool) -> ApiResult<Option<FleetDto>> {
        if !refresh {
            if let Some(snap) = self.rt.fleet.current(&self.rt.context.gate()) {
                return Ok(Some(FleetDto::from(&snap)));
            }
        }
        let snap = self.rt.fleet.load(&self.rt.context).await?;
        Ok(snap.as_ref().map(FleetDto::from))
    }

    /// Why a node of the loaded fleet may not be reachable (Inspect class). One string, checked
    /// by the validator that open_session uses, then looked up in the loaded fleet of the current
    /// generation. The diagnosis reads evidence kept at load time and makes no AWS call.
    pub fn diagnose_node(&self, node_id: &str) -> ApiResult<DiagnosisDto> {
        if node_id.chars().count() > MAX_DIAGNOSE_ID_CHARS {
            return Err(bad("Invalid node ID"));
        }
        validate_node_id(node_id)?;
        let diagnosis = self.rt.fleet.diagnose(node_id, &self.rt.context.gate())?;
        Ok(DiagnosisDto::from(&diagnosis))
    }

    /// RDS instances and Aurora clusters of the context (Inspect): two list calls.
    pub async fn list_databases(&self) -> ApiResult<DatabasesDto> {
        Ok(DatabasesDto::from(&self.rt.databases.list().await?))
    }

    /// Route 53 hosted zones, public and private (Inspect, global service).
    pub async fn list_dns_zones(&self) -> ApiResult<DnsZoneListDto> {
        Ok(DnsZoneListDto::from(&self.rt.dns.zones().await?))
    }

    /// Associated VPCs and records of one hosted zone (Inspect).
    pub async fn get_dns_zone_detail(
        &self,
        zone_id: &str,
        private: bool,
    ) -> ApiResult<DnsZoneDetailDto> {
        check_zone_id(zone_id)?;
        Ok(DnsZoneDetailDto::from(
            &self.rt.dns.zone_detail(zone_id, private).await?,
        ))
    }

    /// One section of one EC2 instance (Inspect): the section name and the instance ID are
    /// checked here, then one service call.
    pub async fn get_instance_detail(
        &self,
        instance_id: &str,
        section: &str,
    ) -> ApiResult<InstanceDetailDto> {
        check_instance_id(instance_id)?;
        let section = Section::parse(section).ok_or_else(|| bad("Invalid section"))?;
        Ok(InstanceDetailDto::from(
            &self
                .rt
                .instance_detail
                .section(instance_id, section)
                .await?,
        ))
    }
    /// Compute Optimizer recommendations of one instance and its volumes (Inspect).
    pub async fn get_instance_recommendations(
        &self,
        instance_id: &str,
    ) -> ApiResult<RecommendationsDto> {
        check_instance_id(instance_id)?;
        Ok(RecommendationsDto::from(
            &self.rt.instance_detail.recommendations(instance_id).await?,
        ))
    }
    /// The dashboard the create button would make: name, link and widget titles (Inspect).
    pub async fn preview_dashboard(&self, instance_id: &str) -> ApiResult<DashboardPreviewDto> {
        check_instance_id(instance_id)?;
        Ok(DashboardPreviewDto::from(
            &self.rt.disks.preview_dashboard(instance_id).await?,
        ))
    }
    /// CloudFront distributions (Inspect, global service).
    pub async fn list_cloudfront_distributions(&self) -> ApiResult<DistributionListDto> {
        Ok(DistributionListDto::from(
            &self.rt.edge.distributions().await?,
        ))
    }
    /// ACM certificates of the context region, and of us-east-1 when asked (Inspect).
    pub async fn list_acm_certificates(
        &self,
        include_us_east_1: bool,
    ) -> ApiResult<CertificateListDto> {
        Ok(CertificateListDto::from(
            &self.rt.edge.certificates(include_us_east_1).await?,
        ))
    }
    /// One ACM certificate with SANs, users and validation state (Inspect).
    pub async fn get_acm_certificate(&self, region: &str, arn: &str) -> ApiResult<CertificateDto> {
        Ok(CertificateDto::from(
            &self.rt.edge.certificate(region, arn).await?,
        ))
    }
    /// Inspect: DynamoDB tables of the context region (ListTables, DescribeTable).
    pub async fn list_dynamodb_tables(&self) -> ApiResult<DynamoTableListDto> {
        Ok(DynamoTableListDto::from(&self.rt.dynamodb.tables().await?))
    }
    /// Inspect: one table with TTL, point-in-time recovery and tags.
    pub async fn get_dynamodb_table(&self, name: &str) -> ApiResult<DynamoTableDetailDto> {
        if name.len() > 255 {
            return Err(bad("Invalid DynamoDB table name"));
        }
        Ok(DynamoTableDetailDto::from(
            &self.rt.dynamodb.table(name).await?,
        ))
    }
    /// Inspect: S3 buckets of the account (ListBuckets; no object is listed).
    pub async fn list_s3_buckets(&self) -> ApiResult<BucketListDto> {
        Ok(BucketListDto::from(&self.rt.s3.buckets().await?))
    }
    /// Inspect: the configuration of one bucket, read in its region.
    pub async fn get_s3_bucket(
        &self,
        name: &str,
        region: Option<&str>,
    ) -> ApiResult<BucketDetailDto> {
        if name.len() > 63 || region.is_some_and(|r| r.len() > 32) {
            return Err(bad("Invalid S3 bucket"));
        }
        Ok(BucketDetailDto::from(
            &self.rt.s3.bucket(name, region).await?,
        ))
    }
    /// Inspect: the metrics of one resource over a time range, one GetMetricData call.
    pub async fn get_metrics(&self, req: MetricsRequest) -> ApiResult<MetricsDto> {
        Ok(MetricsDto::from(
            &self
                .rt
                .metrics
                .panel(
                    &req.kind,
                    &req.id,
                    req.id2.as_deref(),
                    req.region.as_deref(),
                    &req.range,
                )
                .await?,
        ))
    }
    /// Remember which sidebar groups are collapsed. A display preference: no warning, no audit.
    pub fn set_collapsed_groups(&self, groups: &[String]) -> ApiResult<SettingsDto> {
        if groups.len() > MAX_GROUPS
            || groups
                .iter()
                .any(|g| g.is_empty() || g.len() > 40 || has_control(g))
        {
            return Err(bad("Invalid sidebar groups"));
        }
        let mut next = lock(&self.settings).clone();
        next.collapsed_groups = groups.to_vec();
        self.settings_store.save(&next)?;
        *lock(&self.settings) = next.clone();
        Ok(SettingsDto::new(&next, self.rt.demo))
    }
    /// ECS clusters of the context region (Inspect).
    pub async fn list_ecs_clusters(&self) -> ApiResult<EcsClusterListDto> {
        Ok(EcsClusterListDto::from(
            &self.rt.containers.ecs_clusters().await?,
        ))
    }

    /// ECS services of one cluster (Inspect).
    pub async fn list_ecs_services(&self, cluster: &str) -> ApiResult<EcsServiceListDto> {
        check_ecs_name(cluster, "cluster")?;
        Ok(EcsServiceListDto::from(
            &self.rt.containers.ecs_services(cluster).await?,
        ))
    }

    /// ECS tasks of one service with the health summary (Inspect).
    pub async fn list_ecs_tasks(&self, cluster: &str, service: &str) -> ApiResult<EcsTaskListDto> {
        check_ecs_name(cluster, "cluster")?;
        check_ecs_name(service, "service")?;
        Ok(EcsTaskListDto::from(
            &self.rt.containers.ecs_tasks(cluster, service).await?,
        ))
    }

    /// EKS clusters of the context region (Inspect).
    pub async fn list_eks_clusters(&self) -> ApiResult<EksClusterListDto> {
        Ok(EksClusterListDto::from(
            &self.rt.containers.eks_clusters().await?,
        ))
    }

    /// Node groups, Fargate profiles and add-ons of one EKS cluster (Inspect).
    pub async fn get_eks_detail(&self, cluster: &str) -> ApiResult<EksDetailDto> {
        check_eks_name(cluster)?;
        Ok(EksDetailDto::from(
            &self.rt.containers.eks_detail(cluster).await?,
        ))
    }

    /// Select the AWS Config aggregator account (Inventory, ADR-0017). Separate from the main
    /// context; it clears every loaded inventory row.
    pub async fn inventory_select_context(
        &self,
        profile: &str,
        region: &str,
    ) -> ApiResult<ContextDto> {
        if profile.is_empty() || profile.len() > 128 || has_control(profile) {
            return Err(bad("Invalid profile"));
        }
        let ctx = self.rt.inventory.select_context(profile, region).await?;
        Ok(ContextDto::new(&ctx, self.rt.demo))
    }

    /// Configuration aggregators of the inventory context (Inspect).
    pub async fn inventory_list_aggregators(&self) -> ApiResult<InventoryAggregatorListDto> {
        let (items, calls) = self.rt.inventory.aggregators().await?;
        Ok(InventoryAggregatorListDto {
            items: items.iter().map(InventoryAggregatorDto::from).collect(),
            calls: u32::try_from(calls).unwrap_or(u32::MAX),
        })
    }

    /// Discovered resource counts of one aggregator, grouped by `group_by` (Inspect).
    pub async fn inventory_counts(
        &self,
        aggregator: &str,
        group_by: &str,
        resource_type: Option<&str>,
        account_id: Option<&str>,
    ) -> ApiResult<InventoryCountListDto> {
        validate_aggregator_name(aggregator)?;
        let group = CountGroup::parse(group_by).ok_or_else(|| bad("Invalid grouping"))?;
        if let Some(t) = resource_type {
            validate_resource_type(t)?;
        }
        if let Some(a) = account_id {
            validate_account_id(a)?;
        }
        let filter = CountFilter {
            resource_type: resource_type.map(str::to_owned),
            account_id: account_id.map(str::to_owned),
            region: None,
        };
        let (items, calls) = self.rt.inventory.counts(aggregator, group, &filter).await?;
        Ok(InventoryCountListDto::new(&items, calls))
    }

    /// Run the advanced query the backend builds from validated parts; first page (Inspect).
    pub async fn inventory_run(
        &self,
        request: &InventoryRunRequest,
    ) -> ApiResult<InventoryListingDto> {
        validate_aggregator_name(&request.aggregator)?;
        let spec = match request.search.as_deref() {
            Some(text) => QuerySpec::search(
                text,
                Some(request.resource_type.as_str()),
                request.account_id.as_deref(),
                request.region.as_deref(),
            )?,
            None => QuerySpec::new(
                &request.resource_type,
                request.account_id.as_deref(),
                request.region.as_deref(),
            )?,
        };
        let view = self
            .rt
            .inventory
            .run(&request.aggregator, &spec, request.limit, &request.fields)
            .await?;
        Ok(InventoryListingDto::from(&view))
    }

    /// Next page of the current listing (Inspect).
    pub async fn inventory_more(&self, fields: &[String]) -> ApiResult<InventoryListingDto> {
        Ok(InventoryListingDto::from(
            &self.rt.inventory.more(fields).await?,
        ))
    }

    /// Switch to an earlier listing of this context (one per tab). No AWS call.
    pub fn inventory_activate(&self, id: u32, fields: &[String]) -> ApiResult<InventoryListingDto> {
        Ok(InventoryListingDto::from(
            &self.rt.inventory.activate(id, fields)?,
        ))
    }
    /// The loaded rows with other columns. No AWS call.
    pub fn inventory_view(&self, fields: &[String]) -> ApiResult<InventoryListingDto> {
        Ok(InventoryListingDto::from(&self.rt.inventory.view(fields)?))
    }

    /// The configuration item of loaded row `index` (Inspect, one call).
    pub async fn inventory_get_item(&self, index: u32) -> ApiResult<InventoryItemDto> {
        let index = usize::try_from(index).map_err(|_| bad("Unknown row"))?;
        Ok(InventoryItemDto::from(
            &self.rt.inventory.item(index).await?,
        ))
    }

    /// Route 53 Profiles, Resolver rules and endpoints of the context region (Inspect).
    pub async fn list_dns_regional(&self) -> ApiResult<DnsRegionalDto> {
        Ok(DnsRegionalDto::from(&self.rt.dns.regional().await?))
    }

    /// EFS and FSx file systems of the context (Inspect): two list calls.
    pub async fn list_storage(&self) -> ApiResult<StorageListDto> {
        Ok(StorageListDto::from(&self.rt.storage.list().await?))
    }

    /// Mount targets and access points (EFS), volumes and SVMs (FSx) of one file system (Inspect).
    pub async fn get_storage_detail(
        &self,
        service: &str,
        fs_id: &str,
        fs_type: &str,
    ) -> ApiResult<StorageDetailDto> {
        let service =
            StorageService::parse(service).ok_or_else(|| bad("Invalid storage service"))?;
        check_fs_id(fs_id)?;
        let type_ok = match service {
            StorageService::Efs => fs_type == "EFS",
            StorageService::Fsx => FSX_TYPES.contains(&fs_type),
        };
        if !type_ok {
            return Err(bad("Invalid file system type"));
        }
        Ok(StorageDetailDto::from(
            &self.rt.storage.detail(service, fs_id, fs_type).await?,
        ))
    }

    /// Volumes of one EC2 instance (Inspect): DescribeVolumes filtered by the instance.
    pub async fn list_volumes(&self, instance_id: &str) -> ApiResult<Vec<VolumeDto>> {
        check_instance_id(instance_id)?;
        let name = dashboard_name(instance_id);
        let volumes = self.rt.disks.list_volumes(instance_id).await?;
        Ok(volumes.iter().map(|v| VolumeDto::new(v, &name)).collect())
    }

    /// Inspect: sizing advice (IOPS and MiB/s) for the volumes of one instance, from 14 days of
    /// CloudWatch data. Read-only estimate.
    pub async fn get_volume_sizing(&self, instance_id: &str) -> ApiResult<VolumeSizingListDto> {
        check_instance_id(instance_id)?;
        Ok(VolumeSizingListDto::from(
            &self.rt.disks.volume_sizing(instance_id).await?,
        ))
    }
    /// Create or replace the dashboard of one instance (PutDashboard). Audited.
    pub async fn create_dashboard(&self, instance_id: &str) -> ApiResult<DashboardDto> {
        check_instance_id(instance_id)?;
        Ok(DashboardDto::from(
            &self.rt.disks.create_dashboard(instance_id).await?,
        ))
    }

    /// Every EBS volume of the region (Inspect, `DescribeVolumes` pages).
    pub async fn list_ebs_volumes(&self) -> ApiResult<EbsVolumeListDto> {
        Ok(EbsVolumeListDto::from(
            &self.rt.disks.region_volumes().await?,
        ))
    }

    /// Create or replace the performance dashboard of 1 to 20 volumes (PutDashboard). Audited.
    pub async fn create_volume_dashboard(
        &self,
        volume_ids: &[String],
        label: Option<&str>,
        part: Option<u32>,
    ) -> ApiResult<DashboardDto> {
        check_volume_selection(volume_ids)?;
        let label = bulk_label(label, part)?;
        Ok(DashboardDto::from(
            &self
                .rt
                .disks
                .create_volume_dashboard_named(volume_ids, label)
                .await?,
        ))
    }
    /// Inspect: the name and widgets of the dashboard of 1 to 20 volumes, before it is created.
    pub async fn preview_volume_dashboard(
        &self,
        volume_ids: &[String],
        label: Option<&str>,
        part: Option<u32>,
    ) -> ApiResult<DashboardPreviewDto> {
        check_volume_selection(volume_ids)?;
        let label = bulk_label(label, part)?;
        Ok(DashboardPreviewDto::from(
            &self
                .rt
                .disks
                .preview_volume_dashboard(volume_ids, label)
                .await?,
        ))
    }

    /// Delete the dashboard of one instance (DeleteDashboards, that name only). Audited.
    pub async fn delete_dashboard(&self, instance_id: &str) -> ApiResult<()> {
        check_instance_id(instance_id)?;
        Ok(self.rt.disks.delete_dashboard(instance_id).await?)
    }

    /// Analyse CSV text the user picked. Pure: no AWS call and no file access here.
    pub fn import_disk_csv(&self, text: &str) -> ApiResult<DiskAnalysisDto> {
        if text.len() > MAX_CSV_BYTES {
            return Err(bad("The CSV is larger than 5 MiB"));
        }
        Ok(DiskAnalysisDto::from(&analyze_csv(text)?))
    }

    pub async fn open_session(
        &self,
        node_ids: Vec<String>,
        reason: Option<String>,
    ) -> ApiResult<OpenResultDto> {
        validate_node_ids(&node_ids)?;
        if let Some(r) = &reason {
            validate_reason(r)?;
        }
        match self
            .rt
            .sessions
            .open_session(&node_ids, reason.as_deref())
            .await?
        {
            OpenSessions::Started(ids) => Ok(self.session_result(&ids)),
            OpenSessions::ConfirmationRequired { token, prompt } => {
                Ok(confirmation(token, &prompt))
            }
        }
    }

    pub async fn open_tunnel(&self, req: TunnelRequest) -> ApiResult<OpenResultDto> {
        let spec = spec_from(&req)?;
        match self.rt.tunnels.open_tunnel(spec, None).await? {
            OpenTunnel::Started(s) => {
                let mut out = self.tunnel_result(std::slice::from_ref(&s.run_id));
                out.warning = s.warning;
                Ok(out)
            }
            OpenTunnel::ConfirmationRequired { token, prompt } => Ok(confirmation(token, &prompt)),
        }
    }

    /// Answer a confirmation with the token from the previous result.
    /// The backend decides: the UI only returns the token (ADR-0013).
    pub async fn confirm(&self, token: &str) -> ApiResult<OpenResultDto> {
        if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(AppError::confirmation_invalid().into());
        }
        match self.rt.sessions.confirm(token).await {
            Ok(ids) => Ok(self.session_result(&ids)),
            Err(e) if e.kind == spice_core::error::ErrorKind::ConfirmationInvalid => {
                // The token may belong to a tunnel request.
                match self.rt.tunnels.confirm(token).await {
                    Ok(s) => {
                        let mut out = self.tunnel_result(std::slice::from_ref(&s.run_id));
                        out.warning = s.warning;
                        Ok(out)
                    }
                    Err(e2) => Err(e2.into()),
                }
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Stop one run. `sign-in` cancels a sign-in that waits for the browser.
    pub async fn stop(&self, run_id: &str) -> ApiResult<bool> {
        if run_id == SIGN_IN_RUN_ID {
            let token = lock(&self.sign_in).clone();
            return match token {
                Some(t) => {
                    t.cancel();
                    Ok(true)
                }
                None => Err(bad("Unknown run")),
            };
        }
        match parse_run(run_id)? {
            Target::Session(id) => Ok(self.rt.sessions.stop(&id).await?),
            Target::Tunnel(id) => Ok(self.rt.tunnels.stop(&id).await?),
        }
    }

    /// Connect to the local end of a Ready tunnel. Never starts or changes anything.
    pub async fn test_tunnel(&self, run_id: &str, http: bool) -> ApiResult<TunnelTestDto> {
        let Target::Tunnel(id) = parse_run(run_id)? else {
            return Err(bad("Only tunnels can be tested"));
        };
        let port = self
            .rt
            .tunnels
            .list()
            .into_iter()
            .find(|v| v.record.run_id == id)
            .map(|v| v.record.local_port)
            .ok_or_else(|| bad("Unknown run"))?;
        tokio::task::spawn_blocking(move || crate::tunnel_test::test_local(port, http))
            .await
            .map_err(|_| bad("The test did not finish"))
    }
    /// The fixed address of the local end of a Ready tunnel, for the default browser. The UI sends a
    /// run id only: the URL is built here from the registry's port (http, localhost, nothing else).
    pub fn tunnel_browser_url(&self, run_id: &str) -> ApiResult<String> {
        let port = self.ready_tunnel_port(run_id)?;
        exec::browser::local_http_url(port).ok_or_else(|| bad("The tunnel has no local port"))
    }
    /// Open the local end of a Ready tunnel in the default browser, and log it.
    pub fn open_tunnel_in_browser(&self, run_id: &str) -> ApiResult<()> {
        let port = self.ready_tunnel_port(run_id)?;
        match exec::browser::open_local_http(port) {
            Ok(url) => {
                spice_core::applog::info("tunnel", &format!("opened {url} in the browser"));
                Ok(())
            }
            Err(e) => {
                spice_core::applog::warn("tunnel", &format!("browser not opened: {e}"));
                Err(bad("The browser could not be opened"))
            }
        }
    }
    fn ready_tunnel_port(&self, run_id: &str) -> ApiResult<u16> {
        let Target::Tunnel(id) = parse_run(run_id)? else {
            return Err(bad("Only tunnels can be opened in the browser"));
        };
        let view = self
            .rt
            .tunnels
            .list()
            .into_iter()
            .find(|v| v.record.run_id == id)
            .ok_or_else(|| bad("Unknown run"))?;
        if view.record.state != TunnelState::Ready {
            return Err(bad("The tunnel is not Ready"));
        }
        Ok(view.record.local_port)
    }
    pub async fn stop_all(&self) -> ApiResult<()> {
        let sessions = self.rt.sessions.stop_all().await;
        let tunnels = self.rt.tunnels.stop_all().await;
        sessions?;
        tunnels?;
        Ok(())
    }

    /// Runs that are not finished, for the quit dialog.
    pub fn running(&self) -> Vec<RunDto> {
        self.runs().into_iter().filter(is_running).collect()
    }

    pub fn terminal_input(&self, run_id: &str, data: &str) -> ApiResult<()> {
        if data.len() > MAX_INPUT_BYTES {
            return Err(bad("Input is too large"));
        }
        match parse_run(run_id)? {
            Target::Session(id) => Ok(self.rt.sessions.input(&id, data.as_bytes())?),
            Target::Tunnel(_) => Err(bad("Only sessions have a terminal")),
        }
    }

    pub fn terminal_resize(&self, run_id: &str, rows: u32, cols: u32) -> ApiResult<()> {
        let max = u32::from(MAX_TERMINAL_DIMENSION);
        if !(1..=max).contains(&rows) || !(1..=max).contains(&cols) {
            return Err(bad("Invalid terminal size"));
        }
        let (rows, cols) = (
            u16::try_from(rows).map_err(|_| bad("Invalid terminal size"))?,
            u16::try_from(cols).map_err(|_| bad("Invalid terminal size"))?,
        );
        match parse_run(run_id)? {
            Target::Session(id) => Ok(self.rt.sessions.resize(&id, rows, cols)?),
            Target::Tunnel(_) => Err(bad("Only sessions have a terminal")),
        }
    }

    pub fn list_favourites(&self) -> ApiResult<Vec<FavouriteDto>> {
        let Some(c) = self.rt.context.current() else {
            return Ok(Vec::new());
        };
        let all = self
            .favourites
            .list(c.profile.as_str(), c.region.as_str())?;
        Ok(all.iter().map(FavouriteDto::from).collect())
    }

    pub fn save_favourite(&self, name: &str, req: TunnelRequest) -> ApiResult<()> {
        let c = self
            .rt
            .context
            .current()
            .ok_or_else(|| bad("No context selected"))?;
        let spec = spec_from(&req)?;
        if self.favourites.load()?.len() > MAX_FAVOURITES {
            return Err(bad("Too many favourites"));
        }
        Ok(self
            .favourites
            .save_favourite(c.profile.as_str(), c.region.as_str(), name, spec)?)
    }

    pub fn delete_favourite(&self, name: &str) -> ApiResult<()> {
        let c = self
            .rt
            .context
            .current()
            .ok_or_else(|| bad("No context selected"))?;
        Ok(self
            .favourites
            .delete_favourite(c.profile.as_str(), c.region.as_str(), name)?)
    }

    /// Run the version probes again. Blocking work goes to a blocking thread.
    pub async fn preflight(&self) -> ApiResult<PreflightDto> {
        let svc = self.rt.preflight.clone();
        let report = tokio::task::spawn_blocking(move || svc.refresh())
            .await
            .map_err(|_| AppErrorDto::from(AppError::internal("Preflight did not finish")))?;
        Ok(PreflightDto::from(&report))
    }

    /// The first preflight run at start-up. Closes the connect gate when a tool is missing.
    pub async fn startup_preflight(&self) -> PreflightDto {
        let svc = self.rt.preflight.clone();
        match tokio::task::spawn_blocking(move || svc.report()).await {
            Ok(r) => PreflightDto::from(&r),
            Err(_) => {
                PreflightDto::from(&spice_core::domain::preflight::PreflightReport::default())
            }
        }
    }

    pub fn get_settings(&self) -> SettingsDto {
        SettingsDto::new(&lock(&self.settings), self.rt.demo)
    }

    pub async fn set_settings(&self, input: SettingsInput) -> ApiResult<SettingsDto> {
        let mut next = lock(&self.settings).clone();
        validate_patterns(&input.production_patterns)?;
        validate_patterns(&input.read_only_patterns)?;
        if !(1..=60).contains(&input.refresh_minutes) {
            return Err(bad("Refresh minutes must be 1 to 60"));
        }
        for p in [&input.aws_cli_path, &input.plugin_path]
            .into_iter()
            .flatten()
        {
            if p.is_empty() || p.len() > MAX_PATH_LEN || has_control(p) {
                return Err(bad("Invalid tool path"));
            }
            if !std::path::Path::new(p).is_absolute() {
                return Err(bad("Tool paths must be absolute"));
            }
        }
        next.production_patterns = input.production_patterns;
        next.read_only_patterns = input.read_only_patterns;
        next.device_code = input.device_code;
        next.aws_cli_path = input.aws_cli_path;
        next.plugin_path = input.plugin_path;
        next.refresh_minutes = input.refresh_minutes;
        next.update_notice = input.update_notice;
        self.settings_store.save(&next)?;
        *lock(&self.settings) = next.clone();
        let req = AuditRequest::new(AuditAction::SettingsChanged, OpClass::Local);
        if self
            .rt
            .audit
            .record_outcome(req, Outcome::Success, None)
            .await
            .is_err()
        {
            self.warn("Settings were saved but the audit record could not be written");
        }
        self.warn("Changes to patterns, device code and tool paths apply after a restart");
        Ok(SettingsDto::new(&next, self.rt.demo))
    }

    pub async fn verify_audit(&self) -> ApiResult<AuditVerifyDto> {
        Ok(match self.rt.audit.verify().await? {
            Ok(()) => AuditVerifyDto {
                ok: true,
                first_bad: None,
            },
            Err(i) => AuditVerifyDto {
                ok: false,
                first_bad: Some(u32::try_from(i).unwrap_or(u32::MAX)),
            },
        })
    }

    /// Execute mode of the current context (off at start and after a context change).
    pub async fn execute_mode_status(&self) -> ExecModeDto {
        ExecModeDto::from(self.rt.remote_exec.execute_mode_status().await)
    }

    /// Turn execute mode on or off. Turning on writes the audit record first and fails closed.
    pub async fn set_execute_mode(&self, on: bool) -> ApiResult<ExecModeDto> {
        Ok(ExecModeDto::from(
            self.rt.remote_exec.set_execute_mode(on).await?,
        ))
    }

    /// Resolve and store a plan. The inputs are checked here and again by the service. The
    /// document is a fixed key, never a name, and no tag or percentage form exists.
    pub async fn plan_command(&self, req: PlanRequest) -> ApiResult<PlanDto> {
        DocumentKey::parse(&req.document)?;
        validate_exec_targets(&req.node_ids)?;
        validate_commands(&req.commands)?;
        check_limit_fields(req.max_concurrency, req.max_errors, req.timeout_seconds)?;
        let input = PlanInput {
            document: req.document,
            node_ids: req.node_ids,
            commands: req.commands,
            max_concurrency: req.max_concurrency,
            max_errors: req.max_errors,
            timeout_seconds: req.timeout_seconds,
        };
        Ok(PlanDto::from(
            &self.rt.remote_exec.plan_command(&input).await?,
        ))
    }

    /// Resolve and store a patch baseline plan (ADR-0014 amendment). The request has the four
    /// parameters of `AWS-RunPatchBaseline` and the limits. There is no document name.
    pub async fn plan_patch_baseline(&self, req: PatchPlanRequest) -> ApiResult<PlanDto> {
        validate_exec_targets(&req.node_ids)?;
        PatchParams::new(
            &req.operation,
            &req.reboot_option,
            req.install_override_list.as_deref(),
            req.baseline_override.as_deref(),
        )?;
        check_limit_fields(req.max_concurrency, req.max_errors, req.timeout_seconds)?;
        let input = PatchPlanInput {
            node_ids: req.node_ids,
            operation: req.operation,
            reboot_option: req.reboot_option,
            install_override_list: req.install_override_list,
            baseline_override: req.baseline_override,
            max_concurrency: req.max_concurrency,
            max_errors: req.max_errors,
            timeout_seconds: req.timeout_seconds,
        };
        Ok(PlanDto::from(
            &self.rt.remote_exec.plan_patch(&input).await?,
        ))
    }
    /// Inspect: Run Command documents (`DocumentType` Command) of one owner (ADR-0014 amendment 2).
    pub async fn command_list_documents(
        &self,
        owner: &str,
        search: &str,
        next_token: Option<&str>,
    ) -> ApiResult<AutomationDocListDto> {
        DocOwner::parse(owner)?;
        validate_search(search)?;
        if let Some(t) = next_token {
            validate_page_token(t)?;
        }
        Ok(AutomationDocListDto::from(
            &self
                .rt
                .remote_exec
                .list_command_documents(owner, search, next_token)
                .await?,
        ))
    }
    /// Inspect: description and parameter schema of one Run Command document version.
    pub async fn command_describe_document(
        &self,
        name: &str,
        version: &str,
    ) -> ApiResult<AutomationDocDto> {
        validate_document_name(name)?;
        validate_version_choice(version)?;
        Ok(AutomationDocDto::from(
            &self
                .rt
                .remote_exec
                .describe_command_document(name, version)
                .await?,
        ))
    }
    /// Resolve and store a plan for any Run Command document (ADR-0014 amendment 2). The document
    /// name is the one the list gave. Values are checked against the schema in the service, here
    /// only their size and count.
    pub async fn plan_document(&self, req: DocumentPlanRequest) -> ApiResult<PlanDto> {
        validate_document_name(&req.document)?;
        validate_version_choice(&req.version)?;
        validate_exec_targets(&req.node_ids)?;
        check_limit_fields(req.max_concurrency, req.max_errors, req.timeout_seconds)?;
        if req.parameters.len() > MAX_AUTOMATION_PARAMETERS {
            return Err(bad("Too many parameters"));
        }
        for p in &req.parameters {
            if p.name.is_empty() || p.name.len() > 128 || has_control(&p.name) {
                return Err(bad("Invalid parameter name"));
            }
            if p.value.chars().count() > MAX_JSON_CHARS {
                return Err(bad("A parameter value is too long"));
            }
        }
        let input = DocumentPlanInput {
            document: req.document,
            version: req.version,
            node_ids: req.node_ids,
            parameters: req
                .parameters
                .into_iter()
                .map(|p| (p.name, p.value))
                .collect(),
            max_concurrency: req.max_concurrency,
            max_errors: req.max_errors,
            timeout_seconds: req.timeout_seconds,
        };
        Ok(PlanDto::from(
            &self.rt.remote_exec.plan_document(&input).await?,
        ))
    }
    /// Resolve and store a connectivity check plan (ADR-0015). The request carries rows of host
    /// and port and nothing else: no script, document or parameter. The rows are checked here and
    /// again by the domain constructor, which builds the command from the fixed script.
    pub async fn plan_connectivity_check(
        &self,
        req: ConnectivityPlanRequest,
    ) -> ApiResult<PlanDto> {
        validate_exec_targets(&req.node_ids)?;
        let rows: Vec<(String, u16)> = req.rows.into_iter().map(|r| (r.host, r.port)).collect();
        ConnectivityRows::new(&rows)?;
        check_limit_fields(req.max_concurrency, req.max_errors, req.timeout_seconds)?;
        let input = ConnectivityPlanInput {
            node_ids: req.node_ids,
            rows,
            max_concurrency: req.max_concurrency,
            max_errors: req.max_errors,
            timeout_seconds: req.timeout_seconds,
        };
        Ok(PlanDto::from(
            &self.rt.remote_exec.plan_connectivity(&input).await?,
        ))
    }

    /// Parsed results of one node of a connectivity run of this session. One
    /// `GetCommandInvocation` call. Any other run or node is refused before any AWS call.
    pub async fn get_connectivity_result(
        &self,
        run_id: &str,
        node_id: &str,
    ) -> ApiResult<ConnectivityResultDto> {
        PlanId::parse(run_id)?;
        validate_node_id(node_id)?;
        Ok(ConnectivityResultDto::from(
            &self
                .rt
                .remote_exec
                .get_connectivity_result(run_id, node_id)
                .await?,
        ))
    }

    /// Inspect: one page of `ListCommands` (history of Run Command, newest first). One call.
    pub async fn list_command_history(&self, req: HistoryRequest) -> ApiResult<HistoryPageDto> {
        let at = |s: Option<u32>| {
            s.map(|s| time::OffsetDateTime::from_unix_timestamp(i64::from(s)))
                .transpose()
                .map_err(|_| AppError::validation("Invalid date"))
        };
        let filter = HistoryFilter {
            document: req.document,
            status: req.status,
            from: at(req.from_secs)?,
            to: at(req.to_secs)?,
            spiceconex_only: req.spiceconex_only,
            next_token: req.next_token,
        };
        Ok(HistoryPageDto::from(
            &self.rt.remote_exec.list_command_history(&filter).await?,
        ))
    }
    /// Inspect: one command with its nodes (`ListCommands` by ID, `ListCommandInvocations`).
    pub async fn get_command_history(&self, command_id: &str) -> ApiResult<HistoryDetailDto> {
        validate_command_id(command_id)?;
        Ok(HistoryDetailDto::from(
            &self.rt.remote_exec.get_command_history(command_id).await?,
        ))
    }
    /// Inspect: output of one node of a past command. One `GetCommandInvocation` call.
    pub async fn get_command_history_output(
        &self,
        command_id: &str,
        node_id: &str,
    ) -> ApiResult<HistoryOutputDto> {
        validate_command_id(command_id)?;
        validate_node_id(node_id)?;
        Ok(HistoryOutputDto::from(
            &self
                .rt
                .remote_exec
                .get_command_history_output(command_id, node_id)
                .await?,
        ))
    }
    /// Run a stored plan once. The plan id is the only input: there is no confirmation token and
    /// no typed text for this class (ADR-0014).
    pub async fn execute_plan(&self, plan_id: &str) -> ApiResult<CommandRunDto> {
        PlanId::parse(plan_id)?;
        Ok(CommandRunDto::from(
            &self.rt.remote_exec.execute_plan(plan_id).await?,
        ))
    }

    /// One poll of a run of this session. The service holds the schedule, so a faster caller
    /// gets the stored view back without an AWS call.
    pub async fn poll_command(&self, run_id: &str) -> ApiResult<CommandRunDto> {
        PlanId::parse(run_id)?;
        Ok(CommandRunDto::from(
            &self.rt.remote_exec.poll_command(run_id).await?,
        ))
    }

    pub async fn get_invocation_output(&self, run_id: &str, node_id: &str) -> ApiResult<OutputDto> {
        PlanId::parse(run_id)?;
        validate_node_id(node_id)?;
        Ok(OutputDto::from(
            &self
                .rt
                .remote_exec
                .get_invocation_output(run_id, node_id)
                .await?,
        ))
    }

    /// Ask AWS to cancel a command this session sent. A request, not a guarantee.
    pub async fn cancel_command(
        &self,
        run_id: &str,
        node_ids: Option<Vec<String>>,
    ) -> ApiResult<CommandRunDto> {
        PlanId::parse(run_id)?;
        if let Some(ids) = &node_ids {
            validate_exec_targets(ids)?;
        }
        Ok(CommandRunDto::from(
            &self
                .rt
                .remote_exec
                .cancel_command(run_id, node_ids.as_deref())
                .await?,
        ))
    }

    /// Search for a command after a send of unknown outcome. Never resends.
    pub async fn find_command(&self, run_id: &str) -> ApiResult<CommandRunDto> {
        PlanId::parse(run_id)?;
        Ok(CommandRunDto::from(
            &self.rt.remote_exec.find_command(run_id).await?,
        ))
    }

    // ------------------------------------------------------------ automation (M20, ADR-0018)

    /// Inspect: Automation documents of one owner (`amazon`, `self` or `shared`).
    pub async fn automation_list_documents(
        &self,
        owner: &str,
        search: &str,
        next_token: Option<&str>,
    ) -> ApiResult<AutomationDocListDto> {
        DocOwner::parse(owner)?;
        validate_search(search)?;
        if let Some(t) = next_token {
            validate_page_token(t)?;
        }
        Ok(AutomationDocListDto::from(
            &self
                .rt
                .automation
                .list_documents(owner, search, next_token)
                .await?,
        ))
    }

    /// Inspect: description and parameter schema of one document version.
    pub async fn automation_describe_document(
        &self,
        name: &str,
        version: &str,
    ) -> ApiResult<AutomationDocDto> {
        validate_document_name(name)?;
        validate_version_choice(version)?;
        Ok(AutomationDocDto::from(
            &self.rt.automation.describe_document(name, version).await?,
        ))
    }

    /// Resolve and store a plan. Execute mode must be on. Values are checked against the schema
    /// in the domain, here only their size and count.
    pub async fn automation_plan(
        &self,
        req: AutomationPlanRequest,
    ) -> ApiResult<AutomationPlanDto> {
        validate_document_name(&req.document)?;
        validate_version_choice(&req.version)?;
        if req.parameters.len() > MAX_AUTOMATION_PARAMETERS {
            return Err(bad("Too many parameters"));
        }
        for p in &req.parameters {
            if p.name.is_empty() || p.name.len() > 128 || has_control(&p.name) {
                return Err(bad("Invalid parameter name"));
            }
            if p.value.chars().count() > MAX_JSON_CHARS {
                return Err(bad("A parameter value is too long"));
            }
        }
        let input = AutomationPlanInput {
            document: req.document,
            version: req.version,
            parameters: req
                .parameters
                .into_iter()
                .map(|p| (p.name, p.value))
                .collect(),
        };
        Ok(AutomationPlanDto::from(
            &self.rt.automation.plan(&input).await?,
        ))
    }

    /// Run a stored plan once. The plan id is the only input (ADR-0014, ADR-0018).
    pub async fn automation_execute(&self, plan_id: &str) -> ApiResult<AutomationStartDto> {
        PlanId::parse(plan_id)?;
        Ok(AutomationStartDto::from(
            &self.rt.automation.execute(plan_id).await?,
        ))
    }

    /// Inspect: open or poll an execution. The service holds the schedule.
    pub async fn automation_poll(&self, execution_id: &str) -> ApiResult<AutomationExecutionDto> {
        validate_execution_id(execution_id)?;
        Ok(AutomationExecutionDto::from(
            &self.rt.automation.poll(execution_id).await?,
        ))
    }

    /// Inspect: recent executions with filters.
    pub async fn automation_list_executions(
        &self,
        req: AutomationListRequest,
    ) -> ApiResult<AutomationExecutionListDto> {
        if let Some(s) = &req.status {
            validate_status_filter(s)?;
        }
        if let Some(t) = &req.next_token {
            validate_page_token(t)?;
        }
        let prefix = req
            .document_prefix
            .as_deref()
            .filter(|p| !p.trim().is_empty());
        Ok(AutomationExecutionListDto::from(
            &self
                .rt
                .automation
                .list_executions(
                    req.status.as_deref(),
                    prefix.map(str::trim),
                    req.problems_only,
                    req.next_token.as_deref(),
                )
                .await?,
        ))
    }

    /// Ask AWS to cancel an opened execution. A request, not a guarantee.
    pub async fn automation_stop(&self, execution_id: &str) -> ApiResult<AutomationExecutionDto> {
        validate_execution_id(execution_id)?;
        Ok(AutomationExecutionDto::from(
            &self.rt.automation.stop(execution_id).await?,
        ))
    }

    /// Warnings from best-effort audit writes of the Run Command service, for the warning event.
    fn exec_warnings(&self) -> Vec<String> {
        self.rt.remote_exec.take_warnings()
    }

    /// Terminal bytes produced since the last call, in order. The shell calls this every few
    /// milliseconds (keystroke echo latency), while `tick` runs the slower state work.
    pub fn terminal_tick(&self) -> Vec<TerminalDataEvent> {
        let mut terminal = Vec::new();
        for r in self.rt.sessions.list() {
            if let Ok(chunks) = self.rt.sessions.drain_output(&r.run_id) {
                for c in chunks {
                    terminal.push(TerminalDataEvent {
                        run_id: session_run(&r.run_id),
                        data: base64(&c),
                    });
                }
            }
        }
        terminal
    }

    /// Poll both registries once: exits, kill deadlines, tunnel readiness, terminal output.
    pub async fn tick(&self) -> Tick {
        self.rt.sessions.poll_exits().await;
        self.rt.sessions.enforce_kill_deadlines().await;
        self.rt.tunnels.poll().await;
        self.rt.tunnels.check_timeouts().await;
        self.rt.tunnels.enforce_kill_deadlines().await;
        let terminal = self.terminal_tick();
        let runs = self.runs();
        let changed = {
            let mut last = lock(&self.last_runs);
            if last.as_ref() == Some(&runs) {
                false
            } else {
                *last = Some(runs.clone());
                true
            }
        };
        let mut warnings = std::mem::take(&mut *lock(&self.startup_warnings));
        warnings.extend(self.rt.sessions.take_warnings());
        warnings.extend(self.rt.tunnels.take_warnings());
        warnings.extend(self.exec_warnings());
        warnings.extend(self.rt.automation.take_warnings());
        Tick {
            runs: changed.then_some(runs),
            terminal,
            warnings,
        }
    }

    fn warn(&self, text: &str) {
        lock(&self.startup_warnings).push(spice_core::redact::redact(text));
    }

    fn runs(&self) -> Vec<RunDto> {
        let mut out: Vec<RunDto> = self
            .rt
            .sessions
            .list()
            .iter()
            .map(|r| RunDto {
                run_id: session_run(&r.run_id),
                ..RunDto::session(r)
            })
            .collect();
        out.extend(self.rt.tunnels.list().iter().map(|v| RunDto {
            run_id: tunnel_run(&v.record.run_id),
            ..RunDto::tunnel(v)
        }));
        out
    }

    fn session_result(&self, ids: &[RunId]) -> OpenResultDto {
        let wanted: Vec<String> = ids.iter().map(session_run).collect();
        OpenResultDto {
            runs: self
                .runs()
                .into_iter()
                .filter(|r| wanted.contains(&r.run_id))
                .collect(),
            confirmation: None,
            warning: None,
        }
    }

    fn tunnel_result(&self, ids: &[RunId]) -> OpenResultDto {
        let wanted: Vec<String> = ids.iter().map(tunnel_run).collect();
        OpenResultDto {
            runs: self
                .runs()
                .into_iter()
                .filter(|r| wanted.contains(&r.run_id))
                .collect(),
            confirmation: None,
            warning: None,
        }
    }
}

fn is_running(r: &RunDto) -> bool {
    !matches!(
        r.state.as_str(),
        "Ended" | "Failed" | "Failed(Launch)" | "Failed(EarlyExit)" | "Failed(Timeout)"
    )
}

fn confirmation(
    token: String,
    prompt: &spice_core::domain::confirm::ConfirmationPrompt,
) -> OpenResultDto {
    OpenResultDto {
        runs: Vec::new(),
        confirmation: Some(ConfirmationRequiredDto {
            token,
            prompt: ConfirmationPromptDto::from(prompt),
        }),
        warning: None,
    }
}

fn spec_from(req: &TunnelRequest) -> Result<TunnelSpec, AppError> {
    let mode = match req.mode.as_str() {
        "Port" => TunnelMode::Port,
        "RemoteHost" => TunnelMode::RemoteHost,
        _ => return Err(AppError::validation("Unknown tunnel mode")),
    };
    TunnelSpec::new(
        &req.node_id,
        mode,
        req.remote_host.as_deref(),
        req.remote_port,
        req.local_port,
    )
}

fn validate_patterns(patterns: &[String]) -> Result<(), AppErrorDto> {
    if patterns.len() > MAX_PATTERNS {
        return Err(bad("Too many patterns"));
    }
    for p in patterns {
        if p.is_empty()
            || p.len() > MAX_PATTERN_LEN
            || has_control(p)
            || p.chars().any(char::is_whitespace)
        {
            return Err(bad("Invalid pattern"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_ids_parse_with_a_kind_prefix_only() {
        assert!(matches!(parse_run("s-run-3"), Ok(Target::Session(_))));
        assert!(matches!(parse_run("t-run-12"), Ok(Target::Tunnel(_))));
        for bad in [
            "run-3",
            "s-run-",
            "s-run-x",
            "x-run-1",
            "s-run-1; rm",
            "s-run-1234567890123456789",
            "",
        ] {
            assert!(parse_run(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pattern_validation() {
        assert!(validate_patterns(&["prod-*".to_owned()]).is_ok());
        assert!(validate_patterns(&["".to_owned()]).is_err());
        assert!(validate_patterns(&["a b".to_owned()]).is_err());
        assert!(validate_patterns(&["a\u{1b}[2J".to_owned()]).is_err());
        assert!(validate_patterns(&vec!["x".to_owned(); 51]).is_err());
    }
}
