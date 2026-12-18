//! `AppState`: the composed runtime, real or demo. The services are generic over their ports, so
//! the two compositions have different types. This enum is the only place that names both, and
//! the macro forwards every method to the variant in use (no feature flags inside services).
use crate::api::{Api, ApiResult, Tick};
use crate::automation_dto::{
    AutomationDocDto, AutomationDocListDto, AutomationExecutionDto, AutomationExecutionListDto,
    AutomationListRequest, AutomationPlanDto, AutomationPlanRequest, AutomationStartDto,
};
use crate::compose::SystemClock;
use crate::config_api::ConfigApi;
use crate::config_dto::{ConfigDiscoverDto, ConfigPreviewDto, ConfigSetupInput, ConfigWriteDto};
use crate::connectivity_dto::{ConnectivityPlanRequest, ConnectivityResultDto};
use crate::container_dto::{
    EcsClusterListDto, EcsServiceListDto, EcsTaskListDto, EksClusterListDto, EksDetailDto,
};
use crate::data_store_dto::{
    BucketDetailDto, BucketListDto, DynamoTableDetailDto, DynamoTableListDto,
};
use crate::database_dto::DatabasesDto;
use crate::demo_config::DemoConfigFile;
use crate::disk_dto::{
    DashboardDto, DiskAnalysisDto, EbsVolumeListDto, VolumeDto, VolumeSizingListDto,
};
use crate::dns_dto::{DnsRegionalDto, DnsZoneDetailDto, DnsZoneListDto};
use crate::dto::{
    AuditVerifyDto, ContextDto, DiagnosisDto, DiagnosticsDto, FavouriteDto, FleetDto, LogDto,
    OpenResultDto, PreflightDto, ProfileListDto, RunDto, SettingsDto, SettingsInput, TunnelRequest,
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
    InventoryAggregatorListDto, InventoryCountListDto, InventoryItemDto, InventoryListingDto,
    InventoryRunRequest,
};
use crate::metrics_dto::{MetricsDto, MetricsRequest};
use crate::storage_dto::{StorageDetailDto, StorageListDto};
use auth::{CliConfigFile, ExportCredentialsSource};
use aws::SdkAws;
use exec::{ExecHost, ExecToolProbe, TcpPortProbe};
use spice_core::error::AppError;
use spice_core::fakes::{
    FakeAws, FakeCredentials, FakeOrganizations, FakePortProbe, FakeProcess, FakeToolProbe,
};
use store::FileAuditSink;

pub type RealApi = Api<
    SdkAws,
    ExportCredentialsSource,
    FileAuditSink,
    SystemClock,
    ExecHost,
    TcpPortProbe,
    ExecToolProbe,
>;
pub type DemoApi = Api<
    FakeAws,
    FakeCredentials,
    FileAuditSink,
    SystemClock,
    FakeProcess,
    FakePortProbe,
    FakeToolProbe,
>;

pub enum Backend {
    Real(Box<RealApi>),
    Demo(Box<DemoApi>),
}

pub type RealConfig =
    ConfigApi<SdkAws, ExportCredentialsSource, CliConfigFile, FileAuditSink, SystemClock>;
pub type DemoConfig =
    ConfigApi<FakeOrganizations, DemoConfigFile, DemoConfigFile, FileAuditSink, SystemClock>;
/// Create config file (ADR-0019), real or demo.
pub enum ConfigBackend {
    Real(Box<RealConfig>),
    Demo(Box<DemoConfig>),
}
/// Tauri managed state.
pub struct AppState {
    pub backend: Backend,
    pub config: Option<ConfigBackend>,
    /// The audit sink of the real composition, for the degraded-start banner and the archive
    /// action. None in demo mode and in tests that do not need it.
    pub audit_file: Option<std::sync::Arc<FileAuditSink>>,
}
macro_rules! each_config {
    ($self:expr, $a:ident => $body:expr) => {
        match &$self.config {
            Some(ConfigBackend::Real($a)) => $body,
            Some(ConfigBackend::Demo($a)) => $body,
            None => Err(AppError::unsupported("Create config file is not available").into()),
        }
    };
}

macro_rules! each {
    ($self:expr, $a:ident => $body:expr) => {
        match &$self.backend {
            Backend::Real($a) => $body,
            Backend::Demo($a) => $body,
        }
    };
}

impl AppState {
    pub fn new(backend: Backend) -> Self {
        Self {
            backend,
            config: None,
            audit_file: None,
        }
    }
    pub fn with_audit_file(mut self, sink: std::sync::Arc<FileAuditSink>) -> Self {
        self.audit_file = Some(sink);
        self
    }
    /// Whether the audit log works. Read from the sink, never from the UI.
    pub fn audit_status(&self) -> crate::dto::AuditStatusDto {
        match &self.audit_file {
            Some(s) => crate::dto::AuditStatusDto {
                ok: s.degraded_reason().is_none(),
                reason: s.degraded_reason().map(|r| spice_core::redact::redact(&r)),
                folder: s.dir().display().to_string(),
            },
            None => crate::dto::AuditStatusDto {
                ok: true,
                reason: None,
                folder: String::new(),
            },
        }
    }
    /// Archive the broken audit folder (never deleted) and start a new chain. Refused when the
    /// log works.
    pub fn archive_audit_log(&self) -> ApiResult<crate::dto::AuditStatusDto> {
        use spice_core::ports::Clock;
        let Some(s) = &self.audit_file else {
            return Err(spice_core::error::AppError::validation(
                "There is no audit log to archive",
            )
            .into());
        };
        let ts = spice_core::domain::audit::rfc3339(crate::compose::SystemClock.now());
        s.archive_and_reset(&ts, env!("CARGO_PKG_VERSION"))?;
        Ok(self.audit_status())
    }
    pub fn with_config(mut self, config: ConfigBackend) -> Self {
        self.config = Some(config);
        self
    }
    pub async fn profile_region(&self, profile: &str) -> ApiResult<Option<String>> {
        each!(self, a => a.profile_region(profile).await)
    }
    pub async fn get_diagnostics(&self, profile: &str) -> ApiResult<DiagnosticsDto> {
        each!(self, a => a.get_diagnostics(profile).await)
    }
    pub fn read_log(&self, after: u32) -> LogDto {
        LogDto::since(after)
    }
    /// Local: one line in the Log panel about a node picker (Commands, Patch, Connectivity,
    /// Automation): which screen, where its nodes came from and how many it shows. Fixed words
    /// and numbers only, so no free text reaches the log from the UI.
    pub fn log_picker(
        &self,
        screen: &str,
        origin: &str,
        total: u32,
        managed: u32,
        selectable: u32,
    ) -> ApiResult<()> {
        const SCREENS: [&str; 5] = [
            "commands",
            "patch",
            "connectivity",
            "automation",
            "document",
        ];
        const ORIGINS: [&str; 3] = ["fleet-store", "loaded-on-open", "empty"];
        if !SCREENS.contains(&screen) || !ORIGINS.contains(&origin) {
            return Err(AppError::validation("Unknown picker").into());
        }
        spice_core::applog::info(
            "picker",
            &format!(
                "{screen}: source={origin} nodes={total} managed={managed} selectable={selectable}"
            ),
        );
        Ok(())
    }
    pub async fn config_discover(
        &self,
        input: &ConfigSetupInput,
        manual_accounts: Option<&str>,
    ) -> ApiResult<ConfigDiscoverDto> {
        each_config!(self, c => c.discover(input, manual_accounts).await)
    }
    pub async fn config_preview(
        &self,
        input: &ConfigSetupInput,
        include_inactive: bool,
    ) -> ApiResult<ConfigPreviewDto> {
        each_config!(self, c => c.preview(input, include_inactive).await)
    }
    pub async fn config_write(&self, names: &[String]) -> ApiResult<ConfigWriteDto> {
        each_config!(self, c => c.write(names).await)
    }
    pub fn config_cancel(&self) -> ApiResult<bool> {
        each_config!(self, c => Ok(c.cancel()))
    }

    pub fn is_demo(&self) -> bool {
        matches!(self.backend, Backend::Demo(_))
    }

    pub async fn list_profiles(&self) -> ApiResult<ProfileListDto> {
        each!(self, a => a.list_profiles().await)
    }
    pub fn current_context(&self) -> Option<ContextDto> {
        each!(self, a => a.current_context())
    }
    pub async fn select_context(&self, profile: &str, region: &str) -> ApiResult<ContextDto> {
        each!(self, a => a.select_context(profile, region).await)
    }
    pub async fn sign_in(&self, profile: &str) -> ApiResult<()> {
        each!(self, a => a.sign_in(profile).await)
    }
    pub async fn load_fleet(&self, refresh: bool) -> ApiResult<Option<FleetDto>> {
        each!(self, a => a.load_fleet(refresh).await)
    }
    pub fn diagnose_node(&self, node_id: &str) -> ApiResult<DiagnosisDto> {
        each!(self, a => a.diagnose_node(node_id))
    }
    pub async fn list_databases(&self) -> ApiResult<DatabasesDto> {
        each!(self, a => a.list_databases().await)
    }
    pub async fn list_storage(&self) -> ApiResult<StorageListDto> {
        each!(self, a => a.list_storage().await)
    }
    pub async fn list_dns_zones(&self) -> ApiResult<DnsZoneListDto> {
        each!(self, a => a.list_dns_zones().await)
    }
    pub async fn get_dns_zone_detail(
        &self,
        zone_id: &str,
        private: bool,
    ) -> ApiResult<DnsZoneDetailDto> {
        each!(self, a => a.get_dns_zone_detail(zone_id, private).await)
    }
    pub async fn get_instance_detail(
        &self,
        instance_id: &str,
        section: &str,
    ) -> ApiResult<InstanceDetailDto> {
        each!(self, a => a.get_instance_detail(instance_id, section).await)
    }
    pub async fn get_instance_recommendations(
        &self,
        instance_id: &str,
    ) -> ApiResult<RecommendationsDto> {
        each!(self, a => a.get_instance_recommendations(instance_id).await)
    }
    pub async fn preview_dashboard(&self, instance_id: &str) -> ApiResult<DashboardPreviewDto> {
        each!(self, a => a.preview_dashboard(instance_id).await)
    }
    pub async fn list_cloudfront_distributions(&self) -> ApiResult<DistributionListDto> {
        each!(self, a => a.list_cloudfront_distributions().await)
    }
    pub async fn list_acm_certificates(
        &self,
        include_us_east_1: bool,
    ) -> ApiResult<CertificateListDto> {
        each!(self, a => a.list_acm_certificates(include_us_east_1).await)
    }
    pub async fn get_acm_certificate(&self, region: &str, arn: &str) -> ApiResult<CertificateDto> {
        each!(self, a => a.get_acm_certificate(region, arn).await)
    }
    pub async fn list_dynamodb_tables(&self) -> ApiResult<DynamoTableListDto> {
        each!(self, a => a.list_dynamodb_tables().await)
    }
    pub async fn get_dynamodb_table(&self, name: &str) -> ApiResult<DynamoTableDetailDto> {
        each!(self, a => a.get_dynamodb_table(name).await)
    }
    pub async fn list_s3_buckets(&self) -> ApiResult<BucketListDto> {
        each!(self, a => a.list_s3_buckets().await)
    }
    pub async fn get_s3_bucket(
        &self,
        name: &str,
        region: Option<&str>,
    ) -> ApiResult<BucketDetailDto> {
        each!(self, a => a.get_s3_bucket(name, region).await)
    }
    pub async fn list_ebs_volumes(&self) -> ApiResult<EbsVolumeListDto> {
        each!(self, a => a.list_ebs_volumes().await)
    }
    pub async fn create_volume_dashboard(
        &self,
        volume_ids: &[String],
        label: Option<&str>,
        part: Option<u32>,
    ) -> ApiResult<DashboardDto> {
        each!(self, a => a.create_volume_dashboard(volume_ids, label, part).await)
    }
    pub async fn preview_volume_dashboard(
        &self,
        volume_ids: &[String],
        label: Option<&str>,
        part: Option<u32>,
    ) -> ApiResult<DashboardPreviewDto> {
        each!(self, a => a.preview_volume_dashboard(volume_ids, label, part).await)
    }
    pub async fn get_metrics(&self, req: MetricsRequest) -> ApiResult<MetricsDto> {
        each!(self, a => a.get_metrics(req).await)
    }
    pub fn set_collapsed_groups(&self, groups: &[String]) -> ApiResult<SettingsDto> {
        each!(self, a => a.set_collapsed_groups(groups))
    }
    pub async fn list_dns_regional(&self) -> ApiResult<DnsRegionalDto> {
        each!(self, a => a.list_dns_regional().await)
    }
    pub async fn inventory_select_context(
        &self,
        profile: &str,
        region: &str,
    ) -> ApiResult<ContextDto> {
        each!(self, a => a.inventory_select_context(profile, region).await)
    }
    pub async fn inventory_list_aggregators(&self) -> ApiResult<InventoryAggregatorListDto> {
        each!(self, a => a.inventory_list_aggregators().await)
    }
    pub async fn inventory_counts(
        &self,
        aggregator: &str,
        group_by: &str,
        resource_type: Option<&str>,
        account_id: Option<&str>,
    ) -> ApiResult<InventoryCountListDto> {
        each!(self, a => a.inventory_counts(aggregator, group_by, resource_type, account_id).await)
    }
    pub async fn inventory_run(
        &self,
        request: &InventoryRunRequest,
    ) -> ApiResult<InventoryListingDto> {
        each!(self, a => a.inventory_run(request).await)
    }
    pub async fn inventory_more(&self, fields: &[String]) -> ApiResult<InventoryListingDto> {
        each!(self, a => a.inventory_more(fields).await)
    }
    pub fn inventory_activate(&self, id: u32, fields: &[String]) -> ApiResult<InventoryListingDto> {
        each!(self, a => a.inventory_activate(id, fields))
    }
    pub fn inventory_view(&self, fields: &[String]) -> ApiResult<InventoryListingDto> {
        each!(self, a => a.inventory_view(fields))
    }
    pub async fn inventory_get_item(&self, index: u32) -> ApiResult<InventoryItemDto> {
        each!(self, a => a.inventory_get_item(index).await)
    }
    pub async fn list_ecs_clusters(&self) -> ApiResult<EcsClusterListDto> {
        each!(self, a => a.list_ecs_clusters().await)
    }
    pub async fn list_ecs_services(&self, cluster: &str) -> ApiResult<EcsServiceListDto> {
        each!(self, a => a.list_ecs_services(cluster).await)
    }
    pub async fn list_ecs_tasks(&self, cluster: &str, service: &str) -> ApiResult<EcsTaskListDto> {
        each!(self, a => a.list_ecs_tasks(cluster, service).await)
    }
    pub async fn list_eks_clusters(&self) -> ApiResult<EksClusterListDto> {
        each!(self, a => a.list_eks_clusters().await)
    }
    pub async fn get_eks_detail(&self, cluster: &str) -> ApiResult<EksDetailDto> {
        each!(self, a => a.get_eks_detail(cluster).await)
    }
    pub async fn get_storage_detail(
        &self,
        service: &str,
        fs_id: &str,
        fs_type: &str,
    ) -> ApiResult<StorageDetailDto> {
        each!(self, a => a.get_storage_detail(service, fs_id, fs_type).await)
    }
    pub async fn list_volumes(&self, instance_id: &str) -> ApiResult<Vec<VolumeDto>> {
        each!(self, a => a.list_volumes(instance_id).await)
    }
    pub async fn get_volume_sizing(&self, instance_id: &str) -> ApiResult<VolumeSizingListDto> {
        each!(self, a => a.get_volume_sizing(instance_id).await)
    }
    pub async fn create_dashboard(&self, instance_id: &str) -> ApiResult<DashboardDto> {
        each!(self, a => a.create_dashboard(instance_id).await)
    }
    pub async fn delete_dashboard(&self, instance_id: &str) -> ApiResult<()> {
        each!(self, a => a.delete_dashboard(instance_id).await)
    }
    pub fn import_disk_csv(&self, text: &str) -> ApiResult<DiskAnalysisDto> {
        each!(self, a => a.import_disk_csv(text))
    }
    pub async fn open_session(
        &self,
        node_ids: Vec<String>,
        reason: Option<String>,
    ) -> ApiResult<OpenResultDto> {
        each!(self, a => a.open_session(node_ids, reason).await)
    }
    pub async fn open_tunnel(&self, req: TunnelRequest) -> ApiResult<OpenResultDto> {
        each!(self, a => a.open_tunnel(req).await)
    }
    pub async fn confirm(&self, token: &str) -> ApiResult<OpenResultDto> {
        each!(self, a => a.confirm(token).await)
    }
    pub async fn stop(&self, run_id: &str) -> ApiResult<bool> {
        each!(self, a => a.stop(run_id).await)
    }
    pub async fn stop_all(&self) -> ApiResult<()> {
        each!(self, a => a.stop_all().await)
    }
    pub fn running(&self) -> Vec<RunDto> {
        each!(self, a => a.running())
    }
    pub fn terminal_input(&self, run_id: &str, data: &str) -> ApiResult<()> {
        each!(self, a => a.terminal_input(run_id, data))
    }
    pub fn terminal_resize(&self, run_id: &str, rows: u32, cols: u32) -> ApiResult<()> {
        each!(self, a => a.terminal_resize(run_id, rows, cols))
    }
    pub fn list_favourites(&self) -> ApiResult<Vec<FavouriteDto>> {
        each!(self, a => a.list_favourites())
    }
    pub fn save_favourite(&self, name: &str, req: TunnelRequest) -> ApiResult<()> {
        each!(self, a => a.save_favourite(name, req))
    }
    pub fn delete_favourite(&self, name: &str) -> ApiResult<()> {
        each!(self, a => a.delete_favourite(name))
    }
    pub async fn preflight(&self) -> ApiResult<PreflightDto> {
        each!(self, a => a.preflight().await)
    }
    pub async fn startup_preflight(&self) -> PreflightDto {
        each!(self, a => a.startup_preflight().await)
    }
    pub fn get_settings(&self) -> SettingsDto {
        each!(self, a => a.get_settings())
    }
    pub async fn set_settings(&self, input: SettingsInput) -> ApiResult<SettingsDto> {
        each!(self, a => a.set_settings(input).await)
    }
    pub fn open_tunnel_in_browser(&self, run_id: &str) -> ApiResult<()> {
        each!(self, a => a.open_tunnel_in_browser(run_id))
    }
    pub fn tunnel_browser_url(&self, run_id: &str) -> ApiResult<String> {
        each!(self, a => a.tunnel_browser_url(run_id))
    }
    pub async fn test_tunnel(&self, run_id: &str, http: bool) -> ApiResult<TunnelTestDto> {
        each!(self, a => a.test_tunnel(run_id, http).await)
    }
    pub async fn verify_audit(&self) -> ApiResult<AuditVerifyDto> {
        each!(self, a => a.verify_audit().await)
    }
    pub async fn execute_mode_status(&self) -> ExecModeDto {
        each!(self, a => a.execute_mode_status().await)
    }

    pub async fn set_execute_mode(&self, on: bool) -> ApiResult<ExecModeDto> {
        each!(self, a => a.set_execute_mode(on).await)
    }

    pub async fn plan_command(&self, req: PlanRequest) -> ApiResult<PlanDto> {
        each!(self, a => a.plan_command(req).await)
    }

    pub async fn execute_plan(&self, plan_id: &str) -> ApiResult<CommandRunDto> {
        each!(self, a => a.execute_plan(plan_id).await)
    }

    pub async fn poll_command(&self, run_id: &str) -> ApiResult<CommandRunDto> {
        each!(self, a => a.poll_command(run_id).await)
    }

    pub async fn get_invocation_output(&self, run_id: &str, node_id: &str) -> ApiResult<OutputDto> {
        each!(self, a => a.get_invocation_output(run_id, node_id).await)
    }

    pub async fn cancel_command(
        &self,
        run_id: &str,
        node_ids: Option<Vec<String>>,
    ) -> ApiResult<CommandRunDto> {
        each!(self, a => a.cancel_command(run_id, node_ids).await)
    }

    pub async fn find_command(&self, run_id: &str) -> ApiResult<CommandRunDto> {
        each!(self, a => a.find_command(run_id).await)
    }
    pub async fn command_list_documents(
        &self,
        owner: &str,
        search: &str,
        next_token: Option<&str>,
    ) -> ApiResult<AutomationDocListDto> {
        each!(self, a => a.command_list_documents(owner, search, next_token).await)
    }
    pub async fn command_describe_document(
        &self,
        name: &str,
        version: &str,
    ) -> ApiResult<AutomationDocDto> {
        each!(self, a => a.command_describe_document(name, version).await)
    }
    pub async fn plan_document(&self, req: DocumentPlanRequest) -> ApiResult<PlanDto> {
        each!(self, a => a.plan_document(req).await)
    }
    pub async fn plan_patch_baseline(&self, req: PatchPlanRequest) -> ApiResult<PlanDto> {
        each!(self, a => a.plan_patch_baseline(req).await)
    }
    pub async fn plan_connectivity_check(
        &self,
        req: ConnectivityPlanRequest,
    ) -> ApiResult<PlanDto> {
        each!(self, a => a.plan_connectivity_check(req).await)
    }
    pub async fn get_connectivity_result(
        &self,
        run_id: &str,
        node_id: &str,
    ) -> ApiResult<ConnectivityResultDto> {
        each!(self, a => a.get_connectivity_result(run_id, node_id).await)
    }

    pub async fn list_command_history(&self, req: HistoryRequest) -> ApiResult<HistoryPageDto> {
        each!(self, a => a.list_command_history(req).await)
    }
    pub async fn get_command_history(&self, command_id: &str) -> ApiResult<HistoryDetailDto> {
        each!(self, a => a.get_command_history(command_id).await)
    }
    pub async fn get_command_history_output(
        &self,
        command_id: &str,
        node_id: &str,
    ) -> ApiResult<HistoryOutputDto> {
        each!(self, a => a.get_command_history_output(command_id, node_id).await)
    }
    pub async fn automation_list_documents(
        &self,
        owner: &str,
        search: &str,
        next_token: Option<&str>,
    ) -> ApiResult<AutomationDocListDto> {
        each!(self, a => a.automation_list_documents(owner, search, next_token).await)
    }
    pub async fn automation_describe_document(
        &self,
        name: &str,
        version: &str,
    ) -> ApiResult<AutomationDocDto> {
        each!(self, a => a.automation_describe_document(name, version).await)
    }
    pub async fn automation_plan(
        &self,
        req: AutomationPlanRequest,
    ) -> ApiResult<AutomationPlanDto> {
        each!(self, a => a.automation_plan(req).await)
    }
    pub async fn automation_execute(&self, plan_id: &str) -> ApiResult<AutomationStartDto> {
        each!(self, a => a.automation_execute(plan_id).await)
    }
    pub async fn automation_poll(&self, execution_id: &str) -> ApiResult<AutomationExecutionDto> {
        each!(self, a => a.automation_poll(execution_id).await)
    }
    pub async fn automation_list_executions(
        &self,
        req: AutomationListRequest,
    ) -> ApiResult<AutomationExecutionListDto> {
        each!(self, a => a.automation_list_executions(req).await)
    }
    pub async fn automation_stop(&self, execution_id: &str) -> ApiResult<AutomationExecutionDto> {
        each!(self, a => a.automation_stop(execution_id).await)
    }
    pub fn terminal_tick(&self) -> Vec<crate::dto::TerminalDataEvent> {
        each!(self, a => a.terminal_tick())
    }
    pub async fn tick(&self) -> Tick {
        each!(self, a => a.tick().await)
    }
}
