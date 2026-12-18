//! Tauri handlers: thin wrappers over `AppState` (docs/10 section 6). Each handler forwards to
//! the method of the same name, emits the event that goes with it and returns display data.
//! The list is closed: `command_names::COMMAND_NAMES` and `tests/ipc_allowlist.rs` keep it so.
use crate::automation_dto::{
    AutomationDocDto, AutomationDocListDto, AutomationExecutionDto, AutomationExecutionListDto,
    AutomationListRequest, AutomationPlanDto, AutomationPlanRequest, AutomationStartDto,
};
use crate::config_dto::{ConfigDiscoverDto, ConfigPreviewDto, ConfigSetupInput, ConfigWriteDto};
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
    AppErrorDto, AuditStatusDto, AuditVerifyDto, ContextDto, DiagnosisDto, DiagnosticsDto,
    FavouriteDto, FleetDto, LogDto, OpenResultDto, PreflightDto, ProfileListDto, SettingsDto,
    SettingsInput, SigninProgressEvent, TunnelRequest, TunnelTestDto,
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
use crate::state::AppState;
use crate::storage_dto::{StorageDetailDto, StorageListDto};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

type S<'a> = State<'a, Arc<AppState>>;
type R<T> = Result<T, AppErrorDto>;

fn emit<T: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    // A failed emit means the window is gone. Nothing useful can be done with it.
    let _ = app.emit(event, payload);
}

#[tauri::command(rename_all = "snake_case")]
pub async fn list_profiles(state: S<'_>) -> R<ProfileListDto> {
    state.list_profiles().await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn select_context(
    app: AppHandle,
    state: S<'_>,
    profile: String,
    region: String,
) -> R<ContextDto> {
    spice_core::applog::info(
        "context",
        &format!("select context: profile {profile}, region {region}"),
    );
    let result = state.select_context(&profile, &region).await;
    match &result {
        Ok(c) => spice_core::applog::info(
            "context",
            &format!(
                "context selected: account {}, region {}",
                c.account_id, c.region
            ),
        ),
        Err(e) => spice_core::applog::warn(
            "context",
            &format!("select context failed: {} {}", e.kind, e.user_message),
        ),
    }
    // Success or failure, the UI clears its data and shows what the backend holds now.
    emit(&app, "context_changed", state.current_context());
    result
}

#[tauri::command(rename_all = "snake_case")]
pub async fn sign_in(app: AppHandle, state: S<'_>, profile: String) -> R<()> {
    let progress = |s: &str| {
        emit(
            &app,
            "signin_progress",
            SigninProgressEvent {
                state: s.to_owned(),
            },
        );
    };
    spice_core::applog::info(
        "sign-in",
        &format!("sign in requested for profile {profile}"),
    );
    progress("started");
    let result = state.sign_in(&profile).await;
    match &result {
        Ok(()) => spice_core::applog::info("sign-in", "sign in finished"),
        Err(e) => spice_core::applog::warn(
            "sign-in",
            &format!("sign in ended: {} {}", e.kind, e.user_message),
        ),
    }
    progress(match &result {
        Ok(()) => "finished",
        Err(e) if e.kind == "Cancelled" => "cancelled",
        Err(_) => "failed",
    });
    result
}

#[tauri::command(rename_all = "snake_case")]
pub async fn load_fleet(app: AppHandle, state: S<'_>, refresh: bool) -> R<Option<FleetDto>> {
    let fleet = state.load_fleet(refresh).await?;
    if let Some(f) = &fleet {
        emit(&app, "fleet_loaded", f.clone());
    }
    Ok(fleet)
}

/// Inspect class: one node ID of the loaded fleet in, display data out. No AWS call.
#[tauri::command(rename_all = "snake_case")]
pub fn diagnose_node(state: S<'_>, node_id: String) -> R<DiagnosisDto> {
    state.diagnose_node(&node_id)
}
/// Inspect class: DescribeDBInstances and DescribeDBClusters.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_databases(state: S<'_>) -> R<DatabasesDto> {
    state.list_databases().await
}
/// Inspect class: EFS and FSx DescribeFileSystems.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_storage(state: S<'_>) -> R<StorageListDto> {
    state.list_storage().await
}
/// Inspect class: mount targets and access points, or volumes and SVMs, of one file system.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_storage_detail(
    state: S<'_>,
    service: String,
    fs_id: String,
    fs_type: String,
) -> R<StorageDetailDto> {
    state.get_storage_detail(&service, &fs_id, &fs_type).await
}
/// Inspect class: one DescribeVolumes call for one EC2 instance.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_volumes(state: S<'_>, instance_id: String) -> R<Vec<VolumeDto>> {
    state.list_volumes(&instance_id).await
}
/// Inspect class: IOPS and MiB/s advice per volume of one instance (CloudWatch reads only).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_volume_sizing(state: S<'_>, instance_id: String) -> R<VolumeSizingListDto> {
    state.get_volume_sizing(&instance_id).await
}

/// PutDashboard for the dashboard of one instance. Audited, refused in a read-only context.
#[tauri::command(rename_all = "snake_case")]
pub async fn create_dashboard(state: S<'_>, instance_id: String) -> R<DashboardDto> {
    state.create_dashboard(&instance_id).await
}

/// DeleteDashboards for the dashboard of one instance and nothing else.
#[tauri::command(rename_all = "snake_case")]
pub async fn delete_dashboard(state: S<'_>, instance_id: String) -> R<()> {
    state.delete_dashboard(&instance_id).await
}

/// Local analysis of CSV text. No AWS call, no file access.
#[tauri::command(rename_all = "snake_case")]
pub fn import_disk_csv(state: S<'_>, text: String) -> R<DiskAnalysisDto> {
    state.import_disk_csv(&text)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn open_session(
    state: S<'_>,
    node_ids: Vec<String>,
    reason: Option<String>,
) -> R<OpenResultDto> {
    state.open_session(node_ids, reason).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn open_tunnel(state: S<'_>, request: TunnelRequest) -> R<OpenResultDto> {
    state.open_tunnel(request).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn confirm(state: S<'_>, confirmation_token: String) -> R<OpenResultDto> {
    state.confirm(&confirmation_token).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn stop(state: S<'_>, run_id: String) -> R<bool> {
    state.stop(&run_id).await
}

/// Stops every run. With `quit` true the app also exits when that succeeded (quit dialog).
#[tauri::command(rename_all = "snake_case")]
pub async fn stop_all(app: AppHandle, state: S<'_>, quit: bool) -> R<()> {
    state.stop_all().await?;
    if quit {
        app.exit(0);
    }
    Ok(())
}

/// Local: connect to the local port of a running tunnel (and optionally one HTTP HEAD).
#[tauri::command(rename_all = "snake_case")]
pub async fn test_tunnel(state: S<'_>, run_id: String, http: bool) -> R<TunnelTestDto> {
    state.test_tunnel(&run_id, http).await
}
/// Local: open the local end of a Ready tunnel in the default browser. The URL is built in the backend
/// from the registry (http://localhost:<port>/), never taken from the UI.
#[tauri::command(rename_all = "snake_case")]
pub fn open_tunnel_in_browser(state: S<'_>, run_id: String) -> R<()> {
    state.open_tunnel_in_browser(&run_id)
}
#[tauri::command(rename_all = "snake_case")]
pub fn terminal_input(state: S<'_>, run_id: String, data: String) -> R<()> {
    state.terminal_input(&run_id, &data)
}

#[tauri::command(rename_all = "snake_case")]
pub fn terminal_resize(state: S<'_>, run_id: String, rows: u32, cols: u32) -> R<()> {
    state.terminal_resize(&run_id, rows, cols)
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_favourites(state: S<'_>) -> R<Vec<FavouriteDto>> {
    state.list_favourites()
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_favourite(state: S<'_>, name: String, request: TunnelRequest) -> R<()> {
    state.save_favourite(&name, request)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_favourite(state: S<'_>, name: String) -> R<()> {
    state.delete_favourite(&name)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn preflight(state: S<'_>) -> R<PreflightDto> {
    state.preflight().await
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_settings(state: S<'_>) -> SettingsDto {
    state.get_settings()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_settings(state: S<'_>, input: SettingsInput) -> R<SettingsDto> {
    state.set_settings(input).await
}

/// Local class: whether the audit log works (degraded start shows a banner).
#[tauri::command(rename_all = "snake_case")]
pub fn get_audit_status(state: S<'_>) -> AuditStatusDto {
    state.audit_status()
}
/// Local class: archive the broken audit folder and start a new chain (audit_reset first).
#[tauri::command(rename_all = "snake_case")]
pub fn archive_audit_log(state: S<'_>) -> R<AuditStatusDto> {
    state.archive_audit_log()
}
#[tauri::command(rename_all = "snake_case")]
pub async fn verify_audit(state: S<'_>) -> R<AuditVerifyDto> {
    state.verify_audit().await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn execute_mode_status(state: S<'_>) -> R<ExecModeDto> {
    Ok(state.execute_mode_status().await)
}
#[tauri::command(rename_all = "snake_case")]
pub async fn set_execute_mode(state: S<'_>, on: bool) -> R<ExecModeDto> {
    state.set_execute_mode(on).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn plan_command(state: S<'_>, request: PlanRequest) -> R<PlanDto> {
    state.plan_command(request).await
}
/// The only input is the plan id: no confirmation token, no typed text (ADR-0014).
#[tauri::command(rename_all = "snake_case")]
pub async fn execute_plan(state: S<'_>, plan_id: String) -> R<CommandRunDto> {
    state.execute_plan(&plan_id).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn poll_command(state: S<'_>, run_id: String) -> R<CommandRunDto> {
    state.poll_command(&run_id).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn get_invocation_output(state: S<'_>, run_id: String, node_id: String) -> R<OutputDto> {
    state.get_invocation_output(&run_id, &node_id).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn cancel_command(
    state: S<'_>,
    run_id: String,
    node_ids: Option<Vec<String>>,
) -> R<CommandRunDto> {
    state.cancel_command(&run_id, node_ids).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn find_command(state: S<'_>, run_id: String) -> R<CommandRunDto> {
    state.find_command(&run_id).await
}
/// The rows are validated here and again by the domain. There is no field for script text.
#[tauri::command(rename_all = "snake_case")]
pub async fn plan_connectivity_check(state: S<'_>, request: ConnectivityPlanRequest) -> R<PlanDto> {
    state.plan_connectivity_check(request).await
}
/// Inspect class (plan only): the patch form, AWS-RunPatchBaseline with its four parameters.
#[tauri::command(rename_all = "snake_case")]
pub async fn plan_patch_baseline(state: S<'_>, request: PatchPlanRequest) -> R<PlanDto> {
    state.plan_patch_baseline(request).await
}
/// Inspect class: SSM `ListDocuments` (Command, one owner) for the "Any document" chooser.
#[tauri::command(rename_all = "snake_case")]
pub async fn command_list_documents(
    state: S<'_>,
    owner: String,
    search: String,
    next_token: Option<String>,
) -> R<AutomationDocListDto> {
    state
        .command_list_documents(&owner, &search, next_token.as_deref())
        .await
}
/// Inspect class: SSM `DescribeDocument` and `GetDocument` of one Command document.
#[tauri::command(rename_all = "snake_case")]
pub async fn command_describe_document(
    state: S<'_>,
    name: String,
    version: String,
) -> R<AutomationDocDto> {
    state.command_describe_document(&name, &version).await
}
/// Execute class (plan only): resolve and store a plan for any Command document. Execute mode
/// must be on. The send is `execute_plan`.
#[tauri::command(rename_all = "snake_case")]
pub async fn plan_document(state: S<'_>, request: DocumentPlanRequest) -> R<PlanDto> {
    state.plan_document(request).await
}
/// Parsed results of one node of a connectivity run of this session.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_connectivity_result(
    state: S<'_>,
    run_id: String,
    node_id: String,
) -> R<ConnectivityResultDto> {
    state.get_connectivity_result(&run_id, &node_id).await
}

/// Inspect class: one page of `ListCommands` (Commands history).
#[tauri::command(rename_all = "snake_case")]
pub async fn list_command_history(state: S<'_>, request: HistoryRequest) -> R<HistoryPageDto> {
    state.list_command_history(request).await
}
/// Inspect class: one past command and its nodes.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_command_history(state: S<'_>, command_id: String) -> R<HistoryDetailDto> {
    state.get_command_history(&command_id).await
}
/// Inspect class: output of one node of a past command (`GetCommandInvocation`).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_command_history_output(
    state: S<'_>,
    command_id: String,
    node_id: String,
) -> R<HistoryOutputDto> {
    state
        .get_command_history_output(&command_id, &node_id)
        .await
}
/// Inspect class: Route 53 `ListHostedZones` (global service).
#[tauri::command(rename_all = "snake_case")]
pub async fn list_dns_zones(state: S<'_>) -> R<DnsZoneListDto> {
    state.list_dns_zones().await
}

/// Inspect class: associated VPCs and records of one hosted zone.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_dns_zone_detail(
    state: S<'_>,
    zone_id: String,
    private: bool,
) -> R<DnsZoneDetailDto> {
    state.get_dns_zone_detail(&zone_id, private).await
}

/// Inspect class: Route 53 Profiles, Resolver rules and Resolver endpoints of the region.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_dns_regional(state: S<'_>) -> R<DnsRegionalDto> {
    state.list_dns_regional().await
}

/// Inspect class: one section of one instance (`DescribeInstances` and related reads).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_instance_detail(
    state: S<'_>,
    instance_id: String,
    section: String,
) -> R<InstanceDetailDto> {
    state.get_instance_detail(&instance_id, &section).await
}
/// Inspect class: Compute Optimizer recommendations of one instance and its volumes.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_instance_recommendations(
    state: S<'_>,
    instance_id: String,
) -> R<RecommendationsDto> {
    state.get_instance_recommendations(&instance_id).await
}
/// Inspect class: what the performance dashboard would contain. Writes nothing.
#[tauri::command(rename_all = "snake_case")]
pub async fn preview_dashboard(state: S<'_>, instance_id: String) -> R<DashboardPreviewDto> {
    state.preview_dashboard(&instance_id).await
}
/// Inspect class: CloudFront `ListDistributions`.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_cloudfront_distributions(state: S<'_>) -> R<DistributionListDto> {
    state.list_cloudfront_distributions().await
}
/// Inspect class: ACM `ListCertificates` in the context region, optionally also us-east-1.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_acm_certificates(state: S<'_>, include_us_east_1: bool) -> R<CertificateListDto> {
    state.list_acm_certificates(include_us_east_1).await
}
/// Inspect class: ACM `DescribeCertificate`.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_acm_certificate(state: S<'_>, region: String, arn: String) -> R<CertificateDto> {
    state.get_acm_certificate(&region, &arn).await
}
/// Local class: which sidebar groups are collapsed.
#[tauri::command(rename_all = "snake_case")]
pub fn set_collapsed_groups(state: S<'_>, groups: Vec<String>) -> R<SettingsDto> {
    state.set_collapsed_groups(&groups)
}
/// Inspect class: resolve the inventory context (the AWS Config aggregator account).
#[tauri::command(rename_all = "snake_case")]
pub async fn inventory_select_context(
    state: S<'_>,
    profile: String,
    region: String,
) -> R<ContextDto> {
    state.inventory_select_context(&profile, &region).await
}

/// Inspect class: Config `DescribeConfigurationAggregators`.
#[tauri::command(rename_all = "snake_case")]
pub async fn inventory_list_aggregators(state: S<'_>) -> R<InventoryAggregatorListDto> {
    state.inventory_list_aggregators().await
}

/// Inspect class: Config `GetAggregateDiscoveredResourceCounts`.
#[tauri::command(rename_all = "snake_case")]
pub async fn inventory_counts(
    state: S<'_>,
    aggregator: String,
    group_by: String,
    resource_type: Option<String>,
    account_id: Option<String>,
) -> R<InventoryCountListDto> {
    state
        .inventory_counts(
            &aggregator,
            &group_by,
            resource_type.as_deref(),
            account_id.as_deref(),
        )
        .await
}

/// Inspect class: Config `SelectAggregateResourceConfig`, query built by the backend.
#[tauri::command(rename_all = "snake_case")]
pub async fn inventory_run(state: S<'_>, request: InventoryRunRequest) -> R<InventoryListingDto> {
    state.inventory_run(&request).await
}

/// Inspect class: next page of the current inventory listing.
#[tauri::command(rename_all = "snake_case")]
pub async fn inventory_more(state: S<'_>, fields: Vec<String>) -> R<InventoryListingDto> {
    state.inventory_more(&fields).await
}

/// Local: switch to another loaded inventory listing (one per tab). No AWS call.
#[tauri::command(rename_all = "snake_case")]
pub fn inventory_activate(state: S<'_>, id: u32, fields: Vec<String>) -> R<InventoryListingDto> {
    state.inventory_activate(id, &fields)
}
/// Local: the loaded inventory rows with other columns. No AWS call.
#[tauri::command(rename_all = "snake_case")]
pub fn inventory_view(state: S<'_>, fields: Vec<String>) -> R<InventoryListingDto> {
    state.inventory_view(&fields)
}

/// Inspect class: Config `GetAggregateResourceConfig` for one loaded row.
#[tauri::command(rename_all = "snake_case")]
pub async fn inventory_get_item(state: S<'_>, index: u32) -> R<InventoryItemDto> {
    state.inventory_get_item(index).await
}

/// Inspect class: ECS `ListClusters` and `DescribeClusters` of the context region.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_ecs_clusters(state: S<'_>) -> R<EcsClusterListDto> {
    state.list_ecs_clusters().await
}

/// Inspect class: ECS `ListServices` and `DescribeServices` of one cluster.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_ecs_services(state: S<'_>, cluster: String) -> R<EcsServiceListDto> {
    state.list_ecs_services(&cluster).await
}

/// Inspect class: ECS `ListTasks` and `DescribeTasks` of one service.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_ecs_tasks(state: S<'_>, cluster: String, service: String) -> R<EcsTaskListDto> {
    state.list_ecs_tasks(&cluster, &service).await
}

/// Inspect class: EKS `ListClusters` and `DescribeCluster` of the context region.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_eks_clusters(state: S<'_>) -> R<EksClusterListDto> {
    state.list_eks_clusters().await
}

/// Inspect class: node groups, Fargate profiles and add-ons of one EKS cluster.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_eks_detail(state: S<'_>, cluster: String) -> R<EksDetailDto> {
    state.get_eks_detail(&cluster).await
}

// ---------------------------------------------------------------- Automation (M20, ADR-0018)

/// Inspect class: SSM `ListDocuments` (Automation, one owner).
#[tauri::command(rename_all = "snake_case")]
pub async fn automation_list_documents(
    state: S<'_>,
    owner: String,
    search: String,
    next_token: Option<String>,
) -> R<AutomationDocListDto> {
    state
        .automation_list_documents(&owner, &search, next_token.as_deref())
        .await
}
/// Inspect class: SSM `DescribeDocument` and `GetDocument`.
#[tauri::command(rename_all = "snake_case")]
pub async fn automation_describe_document(
    state: S<'_>,
    name: String,
    version: String,
) -> R<AutomationDocDto> {
    state.automation_describe_document(&name, &version).await
}
/// Execute class (plan only): resolve and store an Automation plan. Execute mode must be on.
#[tauri::command(rename_all = "snake_case")]
pub async fn automation_plan(state: S<'_>, request: AutomationPlanRequest) -> R<AutomationPlanDto> {
    state.automation_plan(request).await
}
/// Execute class: `StartAutomationExecution` of a stored plan. The plan id is the only input.
#[tauri::command(rename_all = "snake_case")]
pub async fn automation_execute(state: S<'_>, plan_id: String) -> R<AutomationStartDto> {
    state.automation_execute(&plan_id).await
}
/// Inspect class: `GetAutomationExecution` and `DescribeAutomationStepExecutions`, on schedule.
#[tauri::command(rename_all = "snake_case")]
pub async fn automation_poll(state: S<'_>, execution_id: String) -> R<AutomationExecutionDto> {
    state.automation_poll(&execution_id).await
}
/// Inspect class: `DescribeAutomationExecutions` with filters.
#[tauri::command(rename_all = "snake_case")]
pub async fn automation_list_executions(
    state: S<'_>,
    request: AutomationListRequest,
) -> R<AutomationExecutionListDto> {
    state.automation_list_executions(request).await
}
/// Execute class: `StopAutomationExecution` with Type Cancel. A request, not a guarantee.
#[tauri::command(rename_all = "snake_case")]
pub async fn automation_stop(state: S<'_>, execution_id: String) -> R<AutomationExecutionDto> {
    state.automation_stop(&execution_id).await
}
/// Local: the profile's configured region (`aws configure get region`), for the Region dropdown.
#[tauri::command(rename_all = "snake_case")]
pub async fn profile_region(state: S<'_>, profile: String) -> R<Option<String>> {
    state.profile_region(&profile).await
}
/// Local: the CLI the app uses (path, version, `aws configure list`, last runs). Redacted.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_diagnostics(state: S<'_>, profile: String) -> R<DiagnosticsDto> {
    state.get_diagnostics(&profile).await
}
/// Local: log entries newer than `after`, for the Log panel. Already redacted.
#[tauri::command(rename_all = "snake_case")]
pub fn read_log(state: S<'_>, after: u32) -> LogDto {
    state.read_log(after)
}
/// Inspect: DynamoDB tables of the context region.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_dynamodb_tables(state: S<'_>) -> R<DynamoTableListDto> {
    state.list_dynamodb_tables().await
}
/// Inspect: one DynamoDB table with TTL, point-in-time recovery and tags.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_dynamodb_table(state: S<'_>, name: String) -> R<DynamoTableDetailDto> {
    state.get_dynamodb_table(&name).await
}
/// Inspect: S3 buckets of the account. No object is listed.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_s3_buckets(state: S<'_>) -> R<BucketListDto> {
    state.list_s3_buckets().await
}
/// Inspect: the configuration of one S3 bucket, read in its region.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_s3_bucket(
    state: S<'_>,
    name: String,
    region: Option<String>,
) -> R<BucketDetailDto> {
    state.get_s3_bucket(&name, region.as_deref()).await
}
/// Inspect: every EBS volume of the region.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_ebs_volumes(state: S<'_>) -> R<EbsVolumeListDto> {
    state.list_ebs_volumes().await
}
/// Change (ADR-0016): the performance dashboard of 1 to 20 selected volumes. Audited.
#[tauri::command(rename_all = "snake_case")]
pub async fn create_volume_dashboard(
    state: S<'_>,
    volume_ids: Vec<String>,
    label: Option<String>,
    part: Option<u32>,
) -> R<DashboardDto> {
    state
        .create_volume_dashboard(&volume_ids, label.as_deref(), part)
        .await
}
/// Inspect class: the name and widgets of the dashboard of 1 to 20 volumes. Writes nothing.
#[tauri::command(rename_all = "snake_case")]
pub async fn preview_volume_dashboard(
    state: S<'_>,
    volume_ids: Vec<String>,
    label: Option<String>,
    part: Option<u32>,
) -> R<DashboardPreviewDto> {
    state
        .preview_volume_dashboard(&volume_ids, label.as_deref(), part)
        .await
}
/// Inspect: CloudWatch metrics of one resource (one `GetMetricData` call).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_metrics(state: S<'_>, request: MetricsRequest) -> R<MetricsDto> {
    state.get_metrics(request).await
}
/// Local: a node picker reports where its nodes came from and how many it shows (Log panel).
#[tauri::command(rename_all = "snake_case")]
pub fn log_picker(
    state: S<'_>,
    screen: String,
    origin: String,
    total: u32,
    managed: u32,
    selectable: u32,
) -> R<()> {
    state.log_picker(&screen, &origin, total, managed, selectable)
}
/// Create config file (ADR-0019): sign in to the Organizations account and run `ListAccounts`,
/// or take the pasted `manual_accounts` list (no AWS call).
#[tauri::command(rename_all = "snake_case")]
pub async fn config_discover(
    state: S<'_>,
    input: ConfigSetupInput,
    manual_accounts: Option<String>,
) -> R<ConfigDiscoverDto> {
    state
        .config_discover(&input, manual_accounts.as_deref())
        .await
}
/// Create config file: the profiles to create or update, with their diff. Reads only.
#[tauri::command(rename_all = "snake_case")]
pub async fn config_preview(
    state: S<'_>,
    input: ConfigSetupInput,
    include_inactive: bool,
) -> R<ConfigPreviewDto> {
    state.config_preview(&input, include_inactive).await
}
/// Create config file: back up the AWS config file and write the selected profiles of the last
/// preview through `aws configure set`. Audited.
#[tauri::command(rename_all = "snake_case")]
pub async fn config_write(state: S<'_>, names: Vec<String>) -> R<ConfigWriteDto> {
    state.config_write(&names).await
}
/// Create config file: cancel the running sign-in or listing.
#[tauri::command(rename_all = "snake_case")]
pub fn config_cancel(state: S<'_>) -> R<bool> {
    state.config_cancel()
}
