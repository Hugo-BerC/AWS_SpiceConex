// Typed wrappers over the closed list of backend commands (docs/10 section 6), one function per
// command. Types come from `src/generated/` (ts-rs). No other module calls `invoke`.
import { invoke } from '@tauri-apps/api/core';
import type { AppErrorDto } from './generated/AppErrorDto';
import type { AuditStatusDto } from './generated/AuditStatusDto';
import type { AuditVerifyDto } from './generated/AuditVerifyDto';
import type { TunnelTestDto } from './generated/TunnelTestDto';
import type { AutomationDocDto } from './generated/AutomationDocDto';
import type { AutomationDocListDto } from './generated/AutomationDocListDto';
import type { AutomationExecutionDto } from './generated/AutomationExecutionDto';
import type { AutomationExecutionListDto } from './generated/AutomationExecutionListDto';
import type { AutomationListRequest } from './generated/AutomationListRequest';
import type { AutomationPlanDto } from './generated/AutomationPlanDto';
import type { AutomationPlanRequest } from './generated/AutomationPlanRequest';
import type { AutomationStartDto } from './generated/AutomationStartDto';
import type { CommandRunDto } from './generated/CommandRunDto';
import type { ConfigDiscoverDto } from './generated/ConfigDiscoverDto';
import type { ConfigPreviewDto } from './generated/ConfigPreviewDto';
import type { ConfigSetupInput } from './generated/ConfigSetupInput';
import type { ConfigWriteDto } from './generated/ConfigWriteDto';
import type { ConnectivityPlanRequest } from './generated/ConnectivityPlanRequest';
import type { HistoryDetailDto } from './generated/HistoryDetailDto';
import type { HistoryOutputDto } from './generated/HistoryOutputDto';
import type { HistoryPageDto } from './generated/HistoryPageDto';
import type { HistoryRequest } from './generated/HistoryRequest';
import type { DocumentPlanRequest } from './generated/DocumentPlanRequest';
import type { ConnectivityResultDto } from './generated/ConnectivityResultDto';
import type { ContextDto } from './generated/ContextDto';
import type { DiagnosticsDto } from './generated/DiagnosticsDto';
import type { LogDto } from './generated/LogDto';
import type { EbsVolumeListDto } from './generated/EbsVolumeListDto';
import type { BucketDetailDto } from './generated/BucketDetailDto';
import type { BucketListDto } from './generated/BucketListDto';
import type { DynamoTableDetailDto } from './generated/DynamoTableDetailDto';
import type { DynamoTableListDto } from './generated/DynamoTableListDto';
import type { MetricsDto } from './generated/MetricsDto';
import type { MetricsRequest } from './generated/MetricsRequest';
import type { FavouriteDto } from './generated/FavouriteDto';
import type { CertificateDto } from './generated/CertificateDto';
import type { CertificateListDto } from './generated/CertificateListDto';
import type { DashboardDto } from './generated/DashboardDto';
import type { DashboardPreviewDto } from './generated/DashboardPreviewDto';
import type { DistributionListDto } from './generated/DistributionListDto';
import type { InstanceDetailDto } from './generated/InstanceDetailDto';
import type { RecommendationsDto } from './generated/RecommendationsDto';
import type { EcsClusterListDto } from './generated/EcsClusterListDto';
import type { EcsServiceListDto } from './generated/EcsServiceListDto';
import type { EcsTaskListDto } from './generated/EcsTaskListDto';
import type { EksClusterListDto } from './generated/EksClusterListDto';
import type { EksDetailDto } from './generated/EksDetailDto';
import type { DatabasesDto } from './generated/DatabasesDto';
import type { DnsRegionalDto } from './generated/DnsRegionalDto';
import type { DnsZoneDetailDto } from './generated/DnsZoneDetailDto';
import type { DnsZoneListDto } from './generated/DnsZoneListDto';
import type { StorageDetailDto } from './generated/StorageDetailDto';
import type { StorageListDto } from './generated/StorageListDto';
import type { DiskAnalysisDto } from './generated/DiskAnalysisDto';
import type { VolumeDto } from './generated/VolumeDto';
import type { VolumeSizingListDto } from './generated/VolumeSizingListDto';
import type { DiagnosisDto } from './generated/DiagnosisDto';
import type { ExecModeDto } from './generated/ExecModeDto';
import type { FleetDto } from './generated/FleetDto';
import type { InventoryAggregatorListDto } from './generated/InventoryAggregatorListDto';
import type { InventoryCountListDto } from './generated/InventoryCountListDto';
import type { InventoryItemDto } from './generated/InventoryItemDto';
import type { InventoryListingDto } from './generated/InventoryListingDto';
import type { InventoryRunRequest } from './generated/InventoryRunRequest';
import type { OpenResultDto } from './generated/OpenResultDto';
import type { OutputDto } from './generated/OutputDto';
import type { PlanDto } from './generated/PlanDto';
import type { PatchPlanRequest } from './generated/PatchPlanRequest';
import type { PlanRequest } from './generated/PlanRequest';
import type { PreflightDto } from './generated/PreflightDto';
import type { ProfileListDto } from './generated/ProfileListDto';
import type { SettingsDto } from './generated/SettingsDto';
import type { SettingsInput } from './generated/SettingsInput';
import type { TunnelRequest } from './generated/TunnelRequest';

export const api = {
  listProfiles: () => invoke<ProfileListDto>('list_profiles'),
  selectContext: (profile: string, region: string) =>
    invoke<ContextDto>('select_context', { profile, region }),
  signIn: (profile: string) => invoke<null>('sign_in', { profile }),
  loadFleet: (refresh: boolean) => invoke<FleetDto | null>('load_fleet', { refresh }),
  // Inspect only: a pure function of the loaded fleet, no AWS call (node-diagnostics spec).
  diagnoseNode: (nodeId: string) => invoke<DiagnosisDto>('diagnose_node', { node_id: nodeId }),
  // Disks (M9, ADR-0016). Create and delete are the two CloudWatch writes. The CSV text is analysed
  // locally by the backend: no AWS call.
  listVolumes: (instanceId: string) =>
    invoke<VolumeDto[]>('list_volumes', { instance_id: instanceId }),
  getVolumeSizing: (instanceId: string) =>
    invoke<VolumeSizingListDto>('get_volume_sizing', { instance_id: instanceId }),
  createDashboard: (instanceId: string) =>
    invoke<DashboardDto>('create_dashboard', { instance_id: instanceId }),
  deleteDashboard: (instanceId: string) =>
    invoke<null>('delete_dashboard', { instance_id: instanceId }),
  // Instance detail (read-only): one section at a time, plus Compute Optimizer and the dashboard preview.
  getInstanceDetail: (instanceId: string, section: string) =>
    invoke<InstanceDetailDto>('get_instance_detail', { instance_id: instanceId, section }),
  getInstanceRecommendations: (instanceId: string) =>
    invoke<RecommendationsDto>('get_instance_recommendations', { instance_id: instanceId }),
  previewDashboard: (instanceId: string) =>
    invoke<DashboardPreviewDto>('preview_dashboard', { instance_id: instanceId }),
  // Network (read-only): CloudFront distributions (global) and ACM certificates.
  listCloudfrontDistributions: () =>
    invoke<DistributionListDto>('list_cloudfront_distributions', {}),
  listAcmCertificates: (includeUsEast1: boolean) =>
    invoke<CertificateListDto>('list_acm_certificates', { include_us_east_1: includeUsEast1 }),
  getAcmCertificate: (region: string, arn: string) =>
    invoke<CertificateDto>('get_acm_certificate', { region, arn }),
  // Sidebar: which groups are collapsed (a display preference, saved in the settings).
  setCollapsedGroups: (groups: string[]) => invoke<SettingsDto>('set_collapsed_groups', { groups }), // Databases (M10): read-only RDS and Aurora listing.
  listDatabases: () => invoke<DatabasesDto>('list_databases', {}),
  // Network (M12): read-only Route 53 zones and records (global), Profiles and Resolver (regional).
  listDnsZones: () => invoke<DnsZoneListDto>('list_dns_zones', {}),
  getDnsZoneDetail: (zoneId: string, isPrivate: boolean) =>
    invoke<DnsZoneDetailDto>('get_dns_zone_detail', { zone_id: zoneId, private: isPrivate }),
  listDnsRegional: () => invoke<DnsRegionalDto>('list_dns_regional', {}),
  // Containers (M13): read-only ECS clusters, services and tasks, EKS clusters and their parts.
  listEcsClusters: () => invoke<EcsClusterListDto>('list_ecs_clusters', {}),
  listEcsServices: (cluster: string) => invoke<EcsServiceListDto>('list_ecs_services', { cluster }),
  listEcsTasks: (cluster: string, service: string) =>
    invoke<EcsTaskListDto>('list_ecs_tasks', { cluster, service }),
  listEksClusters: () => invoke<EksClusterListDto>('list_eks_clusters', {}),
  getEksDetail: (cluster: string) => invoke<EksDetailDto>('get_eks_detail', { cluster }),
  // Inventory (ADR-0017): AWS Config aggregator, own context. The backend builds the query from
  // validated parts; no SQL text goes from here. Rows are addressed by index for the detail.
  inventorySelectContext: (profile: string, region: string) =>
    invoke<ContextDto>('inventory_select_context', { profile, region }),
  inventoryListAggregators: () =>
    invoke<InventoryAggregatorListDto>('inventory_list_aggregators', {}),
  inventoryCounts: (
    aggregator: string,
    groupBy: 'resource_type' | 'account_id' | 'aws_region',
    resourceType: string | null,
    accountId: string | null,
  ) =>
    invoke<InventoryCountListDto>('inventory_counts', {
      aggregator,
      group_by: groupBy,
      resource_type: resourceType,
      account_id: accountId,
    }),
  inventoryRun: (request: InventoryRunRequest) =>
    invoke<InventoryListingDto>('inventory_run', { request }),
  inventoryMore: (fields: string[]) => invoke<InventoryListingDto>('inventory_more', { fields }),
  inventoryActivate: (id: number, fields: string[]) =>
    invoke<InventoryListingDto>('inventory_activate', { id, fields }),
  inventoryView: (fields: string[]) => invoke<InventoryListingDto>('inventory_view', { fields }),
  inventoryGetItem: (index: number) => invoke<InventoryItemDto>('inventory_get_item', { index }), // Storage (M11): read-only EFS and FSx listing and detail.
  listStorage: () => invoke<StorageListDto>('list_storage', {}),
  getStorageDetail: (service: string, fsId: string, fsType: string) =>
    invoke<StorageDetailDto>('get_storage_detail', { service, fs_id: fsId, fs_type: fsType }),
  importDiskCsv: (text: string) => invoke<DiskAnalysisDto>('import_disk_csv', { text }),
  openSession: (nodeIds: string[], reason: string | null) =>
    invoke<OpenResultDto>('open_session', { node_ids: nodeIds, reason }),
  openTunnel: (request: TunnelRequest) => invoke<OpenResultDto>('open_tunnel', { request }),
  confirm: (confirmationToken: string) =>
    invoke<OpenResultDto>('confirm', { confirmation_token: confirmationToken }),
  stop: (runId: string) => invoke<boolean>('stop', { run_id: runId }),
  stopAll: (quit: boolean) => invoke<null>('stop_all', { quit }),
  testTunnel: (runId: string, http: boolean) =>
    invoke<TunnelTestDto>('test_tunnel', { run_id: runId, http }),
  // The backend builds http://localhost:<port>/ from the registry; the UI sends the run id only.
  openTunnelInBrowser: (runId: string) => invoke<null>('open_tunnel_in_browser', { run_id: runId }),
  terminalInput: (runId: string, data: string) =>
    invoke<null>('terminal_input', { run_id: runId, data }),
  terminalResize: (runId: string, rows: number, cols: number) =>
    invoke<null>('terminal_resize', { run_id: runId, rows, cols }),
  listFavourites: () => invoke<FavouriteDto[]>('list_favourites'),
  saveFavourite: (name: string, request: TunnelRequest) =>
    invoke<null>('save_favourite', { name, request }),
  deleteFavourite: (name: string) => invoke<null>('delete_favourite', { name }),
  preflight: () => invoke<PreflightDto>('preflight'),
  getSettings: () => invoke<SettingsDto>('get_settings'),
  setSettings: (input: SettingsInput) => invoke<SettingsDto>('set_settings', { input }),
  verifyAudit: () => invoke<AuditVerifyDto>('verify_audit'),
  getAuditStatus: () => invoke<AuditStatusDto | null>('get_audit_status'),
  archiveAuditLog: () => invoke<AuditStatusDto>('archive_audit_log'),
  // Run Command (docs/10 section 6). Execute takes the plan id and nothing else (ADR-0014).
  executeModeStatus: () => invoke<ExecModeDto>('execute_mode_status'),
  setExecuteMode: (on: boolean) => invoke<ExecModeDto>('set_execute_mode', { on }),
  planCommand: (request: PlanRequest) => invoke<PlanDto>('plan_command', { request }),
  executePlan: (planId: string) => invoke<CommandRunDto>('execute_plan', { plan_id: planId }),
  pollCommand: (runId: string) => invoke<CommandRunDto>('poll_command', { run_id: runId }),
  getInvocationOutput: (runId: string, nodeId: string) =>
    invoke<OutputDto>('get_invocation_output', { run_id: runId, node_id: nodeId }),
  cancelCommand: (runId: string, nodeIds: string[] | null) =>
    invoke<CommandRunDto>('cancel_command', { run_id: runId, node_ids: nodeIds }),
  findCommand: (runId: string) => invoke<CommandRunDto>('find_command', { run_id: runId }),
  // Patch baseline (ADR-0014 amendment): AWS-RunPatchBaseline with its four parameters.
  planPatchBaseline: (request: PatchPlanRequest) =>
    invoke<PlanDto>('plan_patch_baseline', { request }),
  // Any Run Command document (ADR-0014 amendment 2): list, schema and plan. The send is executePlan.
  commandListDocuments: (owner: string, search: string, nextToken: string | null) =>
    invoke<AutomationDocListDto>('command_list_documents', {
      owner,
      search,
      next_token: nextToken,
    }),
  commandDescribeDocument: (name: string, version: string) =>
    invoke<AutomationDocDto>('command_describe_document', { name, version }),
  planDocument: (request: DocumentPlanRequest) => invoke<PlanDto>('plan_document', { request }),
  // Connectivity check preset (ADR-0015). The request has rows of host and port, no script.
  planConnectivityCheck: (request: ConnectivityPlanRequest) =>
    invoke<PlanDto>('plan_connectivity_check', { request }),
  // Commands history (read-only): one ListCommands page, one command, one node's output.
  listCommandHistory: (request: HistoryRequest) =>
    invoke<HistoryPageDto>('list_command_history', { request }),
  getCommandHistory: (commandId: string) =>
    invoke<HistoryDetailDto>('get_command_history', { command_id: commandId }),
  getCommandHistoryOutput: (commandId: string, nodeId: string) =>
    invoke<HistoryOutputDto>('get_command_history_output', {
      command_id: commandId,
      node_id: nodeId,
    }),
  getConnectivityResult: (runId: string, nodeId: string) =>
    invoke<ConnectivityResultDto>('get_connectivity_result', { run_id: runId, node_id: nodeId }),
  // Automation runbooks (M20, ADR-0018). Execute takes the plan id only; values go as typed text
  // and are validated by the backend against the document schema.
  automationListDocuments: (owner: string, search: string, nextToken: string | null) =>
    invoke<AutomationDocListDto>('automation_list_documents', {
      owner,
      search,
      next_token: nextToken,
    }),
  automationDescribeDocument: (name: string, version: string) =>
    invoke<AutomationDocDto>('automation_describe_document', { name, version }),
  automationPlan: (request: AutomationPlanRequest) =>
    invoke<AutomationPlanDto>('automation_plan', { request }),
  automationExecute: (planId: string) =>
    invoke<AutomationStartDto>('automation_execute', { plan_id: planId }),
  automationPoll: (executionId: string) =>
    invoke<AutomationExecutionDto>('automation_poll', { execution_id: executionId }),
  automationListExecutions: (request: AutomationListRequest) =>
    invoke<AutomationExecutionListDto>('automation_list_executions', { request }),
  automationStop: (executionId: string) =>
    invoke<AutomationExecutionDto>('automation_stop', { execution_id: executionId }),
  // The profile's configured region (aws configure get region), null when unset.
  getDiagnostics: (profile: string) => invoke<DiagnosticsDto>('get_diagnostics', { profile }),
  readLog: (after: number) => invoke<LogDto>('read_log', { after }),
  // A node picker reports its source and counts to the Log panel (fixed words and numbers).
  logPicker: (
    screen: string,
    origin: 'fleet-store' | 'loaded-on-open' | 'empty',
    total: number,
    managed: number,
    selectable: number,
  ) => invoke<null>('log_picker', { screen, origin, total, managed, selectable }),
  getMetrics: (request: MetricsRequest) => invoke<MetricsDto>('get_metrics', { request }),
  listEbsVolumes: () => invoke<EbsVolumeListDto>('list_ebs_volumes'),
  listDynamodbTables: () => invoke<DynamoTableListDto>('list_dynamodb_tables'),
  getDynamodbTable: (name: string) => invoke<DynamoTableDetailDto>('get_dynamodb_table', { name }),
  listS3Buckets: () => invoke<BucketListDto>('list_s3_buckets'),
  getS3Bucket: (name: string, region: string | null) =>
    invoke<BucketDetailDto>('get_s3_bucket', { name, region }),
  createVolumeDashboard: (volumeIds: string[], label: string | null, part: number | null) =>
    invoke<DashboardDto>('create_volume_dashboard', { volume_ids: volumeIds, label, part }),
  previewVolumeDashboard: (volumeIds: string[], label: string | null, part: number | null) =>
    invoke<DashboardPreviewDto>('preview_volume_dashboard', { volume_ids: volumeIds, label, part }),
  profileRegion: (profile: string) => invoke<string | null>('profile_region', { profile }),
  // Create config file (ADR-0019). Discover signs in to the Organizations account and lists the
  // accounts, or takes the pasted list. Write backs up the config and runs aws configure set.
  configDiscover: (input: ConfigSetupInput, manualAccounts: string | null) =>
    invoke<ConfigDiscoverDto>('config_discover', { input, manual_accounts: manualAccounts }),
  configPreview: (input: ConfigSetupInput, includeInactive: boolean) =>
    invoke<ConfigPreviewDto>('config_preview', { input, include_inactive: includeInactive }),
  configWrite: (names: string[]) => invoke<ConfigWriteDto>('config_write', { names }),
  configCancel: () => invoke<boolean>('config_cancel'),
} as const;

/** Normalise whatever `invoke` rejected with into the error display type. */
export function toAppError(e: unknown): AppErrorDto {
  if (typeof e === 'object' && e !== null && 'user_message' in e && 'kind' in e) {
    return e as AppErrorDto;
  }
  return {
    kind: 'Internal',
    user_message: 'Unexpected error',
    detail_redacted: '',
    denied_action: null,
    recoverable: false,
  };
}
