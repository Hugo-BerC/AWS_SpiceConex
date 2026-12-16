//! Ports: traits with a real adapter and a fake (docs/10 section 2).
//! Async methods return `impl Future + Send`; services are generic over the ports.
use crate::domain::audit::{AuditEntry, AuditRecord};
use crate::domain::automation::{DocOwner, ParamSpec};
use crate::domain::container::{
    EcsCluster, EcsService, EcsTask, EksAddon, EksCluster, EksFargateProfile, EksNodegroup,
};
use crate::domain::context::Generation;
use crate::domain::database::{DbCluster, DbInstance};
use crate::domain::disk::{RegionVolume, Volume};
use crate::domain::dns::{DnsRecord, HostedZone, ResolverEndpoint, ResolverRule, Route53Profile};
use crate::domain::dynamodb::{DynamoTable, TableExtras};
use crate::domain::edge::{Certificate, Distribution};
use crate::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use crate::domain::instance_detail::{
    AmiInfo, InstanceFacts, InstanceRecommendation, SecurityGroup, StatusChecks, SubnetInfo,
    VolumeDetail, VolumeRecommendation,
};
use crate::domain::inventory::{Aggregator, CountFilter, CountGroup, ResourceCount, ResourceKey};
use crate::domain::metrics::{MetricQuery, MetricSeries};
use crate::domain::preflight::Tool;
use crate::domain::region::Region;
use crate::domain::s3::{Bucket, BucketDetail};
use crate::domain::storage::{StorageChild, StorageFs};
use crate::error::AppError;
use crate::secret::Secret;
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;

/// Kind of AWS CLI profile, as discovered from the config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKind {
    Sso,
    Role,
    Static,
    Process,
    MfaUnsupported,
    /// Not looked up: the profile list is exactly what `aws configure list-profiles` prints, and
    /// finding a kind costs one CLI start per key and profile.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileInfo {
    pub name: String,
    pub kind: ProfileKind,
}
/// What happened when the config file was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFileState {
    /// Read and parsed.
    Read,
    /// The path is known and no file is there.
    NotFound,
    /// The file exists and could not be read (permission or I/O error).
    Unreadable,
    /// No path could be resolved: neither `AWS_CONFIG_FILE` nor a home directory is set.
    NoPath,
    /// Profiles come from a built-in list (demo mode).
    Builtin,
}
/// Why a section of the config file is not offered as a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// `[sso-session x]`: shared sign-in settings, not a profile.
    SsoSession,
    /// `[services x]`: endpoint settings, not a profile.
    Services,
    /// A header that is not `[default]`, `[profile x]`, `[sso-session x]` or `[services x]`.
    UnknownSection,
    /// `[profile]` with no name, or a name with a control character.
    InvalidName,
    /// A header with text after the closing bracket that is not a comment, or no closing bracket.
    MalformedHeader,
}
impl SkipReason {
    /// Fixed display text, no config content.
    pub fn text(self) -> &'static str {
        match self {
            Self::SsoSession => "an sso-session section, not a profile",
            Self::Services => "a services section, not a profile",
            Self::UnknownSection => "not a [default] or [profile name] section",
            Self::InvalidName => "the profile name is empty or invalid",
            Self::MalformedHeader => "the section header is malformed",
        }
    }
}
/// A section that was not offered as a profile. `header` is the bracketed text, shortened and
/// stripped of control characters. Key values are never kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedSection {
    pub header: String,
    pub reason: SkipReason,
}
/// Result of profile discovery: where it looked, what it found, what it skipped. No secret values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileReport {
    /// The config path that was read, when one was resolved.
    pub path: Option<String>,
    pub state: ConfigFileState,
    pub profiles: Vec<ProfileInfo>,
    pub skipped: Vec<SkippedSection>,
}
impl ProfileReport {
    /// A report for a source that has no file (demo mode, test fakes).
    pub fn builtin(profiles: Vec<ProfileInfo>) -> Self {
        Self {
            path: None,
            state: ConfigFileState::Builtin,
            profiles,
            skipped: Vec::new(),
        }
    }
}

/// Exit code and redacted stderr of one CLI run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliRunInfo {
    /// `None` when the process was killed, timed out or never started.
    pub exit_code: Option<i32>,
    /// Redacted stderr, or the reason the run did not finish. Bounded.
    pub detail: String,
}

/// Facts about the AWS CLI the app uses. Redacted, no secret values.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliDiagnostics {
    pub aws_path: Option<String>,
    pub aws_version: Option<String>,
    /// The config file the CLI child reads, as the app derives it from the child's environment.
    pub config_path: Option<String>,
    /// `aws configure list --profile <p>` as lines of name, masked value, type and location.
    pub configure_list: Vec<String>,
    pub last_list_profiles: Option<CliRunInfo>,
    pub last_sso_login: Option<CliRunInfo>,
}

/// Short-lived credentials. Never serialised, never printed.
pub struct Credentials {
    pub access_key_id: Secret<String>,
    pub secret_access_key: Secret<String>,
    pub session_token: Option<Secret<String>>,
    pub expiration: Option<OffsetDateTime>,
}

/// Identity returned by `sts:GetCallerIdentity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub account_id: String,
    pub principal_arn: String,
}

/// What an AWS call runs under: credentials, region and the context generation they were built for.
pub struct Scope<'a> {
    pub profile: &'a str,
    pub region: &'a Region,
    pub generation: Generation,
    pub credentials: &'a Credentials,
}

/// One page of `DescribeInstanceInformation`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsmPage {
    pub items: Vec<SsmInstance>,
    pub next_token: Option<String>,
}

/// Input of `StartSession`. `document` of `None` means the default shell document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartSessionRequest {
    pub target: String,
    pub document: Option<String>,
    pub parameters: BTreeMap<String, Vec<String>>,
    pub reason: String,
}
/// Result of `StartSession`. `response` is the JSON handed to the plugin (holds the token).
pub struct StartedSession {
    pub session_id: String,
    pub response: Secret<String>,
}
impl fmt::Debug for StartedSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StartedSession")
            .field("session_id", &self.session_id)
            .finish_non_exhaustive()
    }
}
/// What `DescribeDocument` returns for one document (docs/aws/m8-run-command.md section 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentInfo {
    pub name: String,
    /// Numeric version resolved by the service.
    pub version: String,
    pub hash: String,
    pub hash_type: String,
    pub document_type: String,
    pub owner: String,
    pub status: String,
    pub platform_types: Vec<String>,
    /// Names of the parameters the document defines.
    pub parameter_names: Vec<String>,
}

/// Input of `SendCommand`. Built from a stored plan only. `Targets` is never sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendCommandRequest {
    pub document_name: String,
    pub document_version: String,
    pub document_hash: Option<String>,
    pub document_hash_type: Option<String>,
    pub instance_ids: Vec<String>,
    pub parameters: BTreeMap<String, Vec<String>>,
    pub comment: String,
    pub max_concurrency: String,
    pub max_errors: String,
    pub timeout_seconds: u32,
}

/// One command as returned by `SendCommand` or `ListCommands`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandInfo {
    pub command_id: String,
    pub status: String,
    pub status_details: String,
    pub comment: String,
    pub target_count: u32,
    pub completed_count: u32,
    pub error_count: u32,
    pub delivery_timed_out_count: u32,
    /// Document of the command, as `ListCommands` returns it. Empty after `SendCommand`.
    pub document_name: String,
    pub requested_at: Option<OffsetDateTime>,
    /// Parameters as `ListCommands` returns them (AWS masks secure values).
    pub parameters: BTreeMap<String, Vec<String>>,
}

/// Input of `ListCommands`. The adapter sends `MaxResults` 50 and the `InvokedAfter` and
/// `DocumentName` filters when set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListCommandsRequest {
    pub command_id: Option<String>,
    pub invoked_after: Option<OffsetDateTime>,
    pub document_name: Option<String>,
    pub invoked_before: Option<OffsetDateTime>,
    /// `Pending`, `InProgress`, `Success`, `Cancelled`, `Failed`, `TimedOut` or `Cancelling`.
    pub status: Option<String>,
    pub next_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandsPage {
    pub items: Vec<CommandInfo>,
    pub next_token: Option<String>,
}

/// One node of a command as returned by `ListCommandInvocations` (`Details` false).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvocationInfo {
    pub instance_id: String,
    pub status: String,
    pub status_details: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvocationsPage {
    pub items: Vec<InvocationInfo>,
    pub next_token: Option<String>,
}

/// Output of `GetCommandInvocation`. Untrusted text from the node, cut by the service at
/// 24,000 (stdout) and 8,000 (stderr) characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvocationOutput {
    pub status: String,
    pub status_details: String,
    pub stdout: String,
    pub stderr: String,
    pub response_code: Option<i32>,
}
/// One page of `SelectAggregateResourceConfig`: each result is one JSON object as text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfigQueryPage {
    pub results: Vec<String>,
    pub next_token: Option<String>,
}

/// One document of `ListDocuments` (DocumentType Automation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationDocSummary {
    pub name: String,
    /// `Amazon` or an account ID.
    pub owner: String,
    pub document_version: String,
    pub platform_types: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutomationDocsPage {
    pub items: Vec<AutomationDocSummary>,
    pub next_token: Option<String>,
}
/// A document as `DescribeDocument` and `GetDocument` return it. `content` is the JSON text of
/// the document, `None` when `GetDocument` was denied. `described_params` is what
/// `DescribeDocument` lists (name, type, default, description only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationDocument {
    pub name: String,
    /// Numeric version resolved by the service.
    pub version: String,
    pub hash: String,
    pub hash_type: String,
    pub document_type: String,
    pub owner: String,
    pub status: String,
    pub description: String,
    pub platform_types: Vec<String>,
    pub described_params: Vec<ParamSpec>,
    pub content: Option<String>,
}
/// Input of `StartAutomationExecution`. Built from a stored plan only: `Mode` is Auto, and no
/// targets, target locations, tags or maps are ever sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartAutomationRequest {
    pub document_name: String,
    pub document_version: String,
    pub parameters: BTreeMap<String, Vec<String>>,
    pub client_token: String,
}
/// An execution as `GetAutomationExecution` or `DescribeAutomationExecutions` returns it.
/// Untrusted text from AWS and from the runbook.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutomationExecution {
    pub execution_id: String,
    pub document_name: String,
    pub document_version: String,
    pub status: String,
    pub failure_message: Option<String>,
    pub start: Option<OffsetDateTime>,
    pub end: Option<OffsetDateTime>,
    pub executed_by: Option<String>,
    pub parent_execution_id: Option<String>,
    pub current_step: Option<String>,
    pub current_action: Option<String>,
    pub outputs: BTreeMap<String, Vec<String>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutomationExecutionsPage {
    pub items: Vec<AutomationExecution>,
    pub next_token: Option<String>,
}
/// One step of an execution (`DescribeAutomationStepExecutions`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutomationStep {
    pub name: String,
    pub action: String,
    pub status: String,
    pub start: Option<OffsetDateTime>,
    pub end: Option<OffsetDateTime>,
    pub failure_message: Option<String>,
    pub outputs: BTreeMap<String, Vec<String>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutomationStepsPage {
    pub items: Vec<AutomationStep>,
    pub next_token: Option<String>,
}
/// Input of `DescribeAutomationExecutions`: an `ExecutionStatus` filter with one or more values
/// and a `DocumentNamePrefix` filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListAutomationExecutionsRequest {
    pub statuses: Vec<String>,
    pub document_prefix: Option<String>,
    pub next_token: Option<String>,
}
/// AWS operations: reads (M2), the two session calls (M3) and Run Command (M8). `StartSession`,
/// `TerminateSession`, `SendCommand` and `CancelCommand` are never retried.
pub trait AwsApi: Send + Sync {
    fn caller_identity(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Identity, AppError>> + Send;

    fn describe_instance_information(
        &self,
        scope: &Scope<'_>,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<SsmPage, AppError>> + Send;

    fn describe_instances(
        &self,
        scope: &Scope<'_>,
        instance_ids: &[String],
    ) -> impl Future<Output = Result<Vec<Ec2Instance>, AppError>> + Send;
    fn start_session(
        &self,
        scope: &Scope<'_>,
        request: &StartSessionRequest,
    ) -> impl Future<Output = Result<StartedSession, AppError>> + Send;
    fn terminate_session(
        &self,
        scope: &Scope<'_>,
        session_id: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// `DescribeDocument` with `$DEFAULT`. Read client.
    fn describe_document(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> impl Future<Output = Result<DocumentInfo, AppError>> + Send;

    /// `SendCommand`. Never retried: an ambiguous failure must reach the caller as `Network`.
    fn send_command(
        &self,
        scope: &Scope<'_>,
        request: &SendCommandRequest,
    ) -> impl Future<Output = Result<CommandInfo, AppError>> + Send;

    fn list_commands(
        &self,
        scope: &Scope<'_>,
        request: &ListCommandsRequest,
    ) -> impl Future<Output = Result<CommandsPage, AppError>> + Send;

    fn list_command_invocations(
        &self,
        scope: &Scope<'_>,
        command_id: &str,
        page_token: Option<&str>,
    ) -> impl Future<Output = Result<InvocationsPage, AppError>> + Send;

    /// `InvocationDoesNotExist` maps to `Validation` with `INVOCATION_DOES_NOT_EXIST` in the detail.
    fn get_command_invocation(
        &self,
        scope: &Scope<'_>,
        command_id: &str,
        instance_id: &str,
    ) -> impl Future<Output = Result<InvocationOutput, AppError>> + Send;

    /// `CancelCommand`. `None` cancels on every node. Never retried.
    fn cancel_command(
        &self,
        scope: &Scope<'_>,
        command_id: &str,
        instance_ids: Option<&[String]>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
    /// `DescribeDBInstances`, all pages (M10). Read client.
    fn describe_db_instances(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<DbInstance>, AppError>> + Send;
    /// `DescribeDBClusters`, all pages (M10). Read client.
    fn describe_db_clusters(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<DbCluster>, AppError>> + Send;
    /// EFS `DescribeFileSystems`, all pages (M11). Read client.
    fn describe_efs_file_systems(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<StorageFs>, AppError>> + Send;
    /// FSx `DescribeFileSystems`, all pages (M11). Read client.
    fn describe_fsx_file_systems(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<StorageFs>, AppError>> + Send;
    /// EFS `DescribeMountTargets` of one file system (M11).
    fn describe_efs_mount_targets(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> impl Future<Output = Result<Vec<StorageChild>, AppError>> + Send;
    /// EFS `DescribeAccessPoints` of one file system (M11).
    fn describe_efs_access_points(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> impl Future<Output = Result<Vec<StorageChild>, AppError>> + Send;
    /// FSx `DescribeVolumes` of one file system (ONTAP and OpenZFS) (M11).
    fn describe_fsx_volumes(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> impl Future<Output = Result<Vec<StorageChild>, AppError>> + Send;
    /// FSx `DescribeStorageVirtualMachines` of one file system (ONTAP) (M11).
    fn describe_fsx_svms(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> impl Future<Output = Result<Vec<StorageChild>, AppError>> + Send;
    /// Route 53 `ListHostedZones`, all pages (M12). Global service. Read client.
    fn list_hosted_zones(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<HostedZone>, AppError>> + Send;
    /// Route 53 `GetHostedZone`: the VPCs of a private zone as `vpc-id (region)` (M12).
    fn get_hosted_zone_vpcs(
        &self,
        scope: &Scope<'_>,
        zone_id: &str,
    ) -> impl Future<Output = Result<Vec<String>, AppError>> + Send;
    /// Route 53 `ListResourceRecordSets` of one zone, all pages (M12).
    fn list_record_sets(
        &self,
        scope: &Scope<'_>,
        zone_id: &str,
    ) -> impl Future<Output = Result<Vec<DnsRecord>, AppError>> + Send;
    /// Route 53 Profiles with associated VPCs and resources (M12). Regional.
    fn list_route53_profiles(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<Route53Profile>, AppError>> + Send;
    /// Resolver rules with their VPC associations (M12). Regional.
    fn list_resolver_rules(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<ResolverRule>, AppError>> + Send;
    /// Resolver endpoints with their IP addresses (M12). Regional.
    fn list_resolver_endpoints(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<ResolverEndpoint>, AppError>> + Send;
    /// ECS `ListClusters` and `DescribeClusters`, all pages (M13). Regional. Read client.
    fn list_ecs_clusters(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<EcsCluster>, AppError>> + Send;
    /// ECS `ListServices` and `DescribeServices` in batches of 10 (M13).
    fn list_ecs_services(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> impl Future<Output = Result<Vec<EcsService>, AppError>> + Send;
    /// ECS `ListTasks` (running and recently stopped) and `DescribeTasks` in batches of 100 (M13).
    fn list_ecs_tasks(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
        service: &str,
    ) -> impl Future<Output = Result<Vec<EcsTask>, AppError>> + Send;
    /// EKS `ListClusters` and `DescribeCluster` (M13). Regional.
    fn list_eks_clusters(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<EksCluster>, AppError>> + Send;
    /// EKS `ListNodegroups` and `DescribeNodegroup` (M13).
    fn list_eks_nodegroups(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> impl Future<Output = Result<Vec<EksNodegroup>, AppError>> + Send;
    /// EKS `ListFargateProfiles` and `DescribeFargateProfile` (M13).
    fn list_eks_fargate_profiles(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> impl Future<Output = Result<Vec<EksFargateProfile>, AppError>> + Send;
    /// EKS `ListAddons` and `DescribeAddon` (M13).
    fn list_eks_addons(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> impl Future<Output = Result<Vec<EksAddon>, AppError>> + Send;
    /// `DescribeVolumes` filtered by the instance the volumes are attached to (M9). Read client.
    fn describe_volumes(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> impl Future<Output = Result<Vec<Volume>, AppError>> + Send;
    /// `DescribeVolumes` of the region, all pages (EBS page). Read client.
    fn describe_region_volumes(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<RegionVolume>, AppError>> + Send;
    /// `PutDashboard` (M9, ADR-0016). A write: never retried. `body` is the dashboard JSON.
    fn put_dashboard(
        &self,
        scope: &Scope<'_>,
        name: &str,
        body: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
    /// `DeleteDashboards` for one dashboard (M9, ADR-0016). A write: never retried.
    fn delete_dashboard(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
    /// `DescribeInstances` for one instance, with everything the detail sections need. `None`
    /// when the instance does not exist. Read client.
    fn describe_instance_facts(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> impl Future<Output = Result<Option<InstanceFacts>, AppError>> + Send;
    /// `DescribeImages` for one AMI. `None` for a deregistered or not visible image.
    fn describe_image(
        &self,
        scope: &Scope<'_>,
        image_id: &str,
    ) -> impl Future<Output = Result<Option<AmiInfo>, AppError>> + Send;
    /// `DescribeVolumes` of an instance with encryption and key.
    fn describe_instance_volumes(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> impl Future<Output = Result<Vec<VolumeDetail>, AppError>> + Send;
    /// `DescribeSecurityGroups` by ID, with inbound and outbound rules as text.
    fn describe_security_groups(
        &self,
        scope: &Scope<'_>,
        group_ids: &[String],
    ) -> impl Future<Output = Result<Vec<SecurityGroup>, AppError>> + Send;
    /// `DescribeSubnets` by ID.
    fn describe_subnets(
        &self,
        scope: &Scope<'_>,
        subnet_ids: &[String],
    ) -> impl Future<Output = Result<Vec<SubnetInfo>, AppError>> + Send;
    /// `DescribeAddresses` filtered by instance: the Elastic IPs attached to it.
    fn describe_instance_addresses(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> impl Future<Output = Result<Vec<String>, AppError>> + Send;
    /// `DescribeInstanceStatus` including stopped instances. `None` when no status is reported.
    fn describe_instance_status(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> impl Future<Output = Result<Option<StatusChecks>, AppError>> + Send;
    /// Compute Optimizer `GetEC2InstanceRecommendations`. `None` when there is no recommendation.
    /// An account that has not opted in fails with `Unsupported` and `OptInRequiredException` in
    /// the detail.
    fn get_instance_recommendation(
        &self,
        scope: &Scope<'_>,
        instance_arn: &str,
    ) -> impl Future<Output = Result<Option<InstanceRecommendation>, AppError>> + Send;
    /// Compute Optimizer `GetEBSVolumeRecommendations`.
    fn get_volume_recommendations(
        &self,
        scope: &Scope<'_>,
        volume_arns: &[String],
    ) -> impl Future<Output = Result<Vec<VolumeRecommendation>, AppError>> + Send;
    /// CloudFront `ListDistributions`, all pages. Global service. Read client.
    fn list_cloudfront_distributions(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<Distribution>, AppError>> + Send;
    /// ACM `ListCertificates` (all statuses and key types), all pages, in `region`.
    fn list_acm_certificates(
        &self,
        scope: &Scope<'_>,
        region: &str,
    ) -> impl Future<Output = Result<Vec<Certificate>, AppError>> + Send;
    /// ACM `DescribeCertificate` in `region`.
    fn describe_acm_certificate(
        &self,
        scope: &Scope<'_>,
        region: &str,
        arn: &str,
    ) -> impl Future<Output = Result<Certificate, AppError>> + Send;
    /// DynamoDB `ListTables`, all pages: table names of the context region. Read client.
    fn list_dynamodb_tables(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<String>, AppError>> + Send;
    /// DynamoDB `DescribeTable`.
    fn describe_dynamodb_table(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> impl Future<Output = Result<DynamoTable, AppError>> + Send;
    /// `DescribeTimeToLive`, `DescribeContinuousBackups` and `ListTagsOfResource` of one
    /// table: `(ttl, pitr, tags, notes)`. A refused part becomes a note.
    fn dynamodb_table_extras(
        &self,
        scope: &Scope<'_>,
        name: &str,
        arn: Option<&str>,
    ) -> impl Future<Output = Result<TableExtras, AppError>> + Send;
    /// S3 `ListBuckets`, all pages (no object is listed). Read client.
    fn list_s3_buckets(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<Bucket>, AppError>> + Send;
    /// S3 `GetBucketLocation`: the bucket's region.
    fn s3_bucket_region(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> impl Future<Output = Result<String, AppError>> + Send;
    /// The configuration reads of one bucket with a client of its region: versioning,
    /// encryption, Block Public Access, policy status, object lock, lifecycle, replication,
    /// logging and tags. A refused or failed part becomes a note.
    fn s3_bucket_detail(
        &self,
        scope: &Scope<'_>,
        region: &str,
        name: &str,
    ) -> impl Future<Output = Result<BucketDetail, AppError>> + Send;
    /// CloudWatch `GetMetricData` for one panel: every query in one call (all pages of the
    /// answer), over `[start, end]` unix seconds with `period` seconds per point. Read client.
    fn get_metric_data(
        &self,
        scope: &Scope<'_>,
        region: &str,
        queries: &[MetricQuery],
        start: i64,
        end: i64,
        period: u32,
    ) -> impl Future<Output = Result<Vec<MetricSeries>, AppError>> + Send;
    /// Config `DescribeConfigurationAggregators`, all pages (Inventory, ADR-0017). Read client.
    fn describe_config_aggregators(
        &self,
        scope: &Scope<'_>,
    ) -> impl Future<Output = Result<Vec<Aggregator>, AppError>> + Send;
    /// Config `GetAggregateDiscoveredResourceCounts` grouped by `group`, all pages.
    fn aggregate_resource_counts(
        &self,
        scope: &Scope<'_>,
        aggregator: &str,
        group: CountGroup,
        filter: &CountFilter,
    ) -> impl Future<Output = Result<Vec<ResourceCount>, AppError>> + Send;
    /// Config `SelectAggregateResourceConfig`, one page. `query` is built by `QuerySpec::sql`.
    fn select_aggregate_resource_config(
        &self,
        scope: &Scope<'_>,
        aggregator: &str,
        query: &str,
        limit: u32,
        next_token: Option<&str>,
    ) -> impl Future<Output = Result<ConfigQueryPage, AppError>> + Send;
    /// Config `GetAggregateResourceConfig`: the full configuration item as a JSON object.
    fn get_aggregate_resource_config(
        &self,
        scope: &Scope<'_>,
        aggregator: &str,
        key: &ResourceKey,
    ) -> impl Future<Output = Result<serde_json::Value, AppError>> + Send;
    /// `ListDocuments` with `DocumentType` Automation and the `Owner` filter, one page (M20).
    fn list_automation_documents(
        &self,
        scope: &Scope<'_>,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> impl Future<Output = Result<AutomationDocsPage, AppError>> + Send;
    /// `DescribeDocument` and `GetDocument` for one document. `version` is `$DEFAULT`, `$LATEST`
    /// or a number. The result carries the numeric version.
    fn describe_automation_document(
        &self,
        scope: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> impl Future<Output = Result<AutomationDocument, AppError>> + Send;
    /// `ListDocuments` with `DocumentType` Command and the `Owner` filter, one page. Run Command
    /// can run any of these (ADR-0014 amendment 2).
    fn list_command_documents(
        &self,
        scope: &Scope<'_>,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> impl Future<Output = Result<AutomationDocsPage, AppError>> + Send;
    /// `DescribeDocument` and `GetDocument` for one Command document: the parameter schema.
    fn describe_command_document(
        &self,
        scope: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> impl Future<Output = Result<AutomationDocument, AppError>> + Send;
    /// `StartAutomationExecution`. One attempt: an ambiguous failure reaches the caller as
    /// `Network`, and the service may repeat the call once with the same `client_token`.
    fn start_automation_execution(
        &self,
        scope: &Scope<'_>,
        request: &StartAutomationRequest,
    ) -> impl Future<Output = Result<String, AppError>> + Send;
    fn get_automation_execution(
        &self,
        scope: &Scope<'_>,
        execution_id: &str,
    ) -> impl Future<Output = Result<AutomationExecution, AppError>> + Send;
    fn describe_automation_step_executions(
        &self,
        scope: &Scope<'_>,
        execution_id: &str,
        next_token: Option<&str>,
    ) -> impl Future<Output = Result<AutomationStepsPage, AppError>> + Send;
    fn list_automation_executions(
        &self,
        scope: &Scope<'_>,
        request: &ListAutomationExecutionsRequest,
    ) -> impl Future<Output = Result<AutomationExecutionsPage, AppError>> + Send;
    /// `StopAutomationExecution` with `Type` Cancel. Never retried.
    fn stop_automation_execution(
        &self,
        scope: &Scope<'_>,
        execution_id: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

pub trait CredentialSource: Send + Sync {
    fn list_profiles(&self) -> impl Future<Output = Result<Vec<ProfileInfo>, AppError>> + Send;

    /// Profiles plus the path read and the skipped sections. Sources without a file keep the default.
    fn profile_report(&self) -> impl Future<Output = Result<ProfileReport, AppError>> + Send {
        async { Ok(ProfileReport::builtin(self.list_profiles().await?)) }
    }

    /// The profile's configured `region` (`aws configure get region`), `None` when unset.
    /// Sources without a config file keep the default.
    fn profile_region(&self, _profile: &str) -> impl Future<Output = Option<String>> + Send {
        async { None }
    }

    /// What the CLI adapter can tell about itself and its last runs, for the Diagnostics panel.
    /// Sources without a CLI keep the default (empty).
    fn diagnostics(&self, _profile: &str) -> impl Future<Output = CliDiagnostics> + Send {
        async { CliDiagnostics::default() }
    }

    fn resolve(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<Credentials, AppError>> + Send;

    fn sign_in(
        &self,
        profile: &str,
        cancel: &CancellationToken,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

/// One page of Organizations `ListAccounts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgAccountsPage {
    pub accounts: Vec<crate::domain::config_gen::OrgAccount>,
    pub next_token: Option<String>,
}

/// AWS Organizations, read-only: the account list for Create config file (ADR-0019).
/// Real: `aws::SdkAws`. Fake: `FakeOrganizations`.
pub trait OrgApi: Send + Sync {
    /// `ListAccounts`, one page. A read: standard retry.
    fn list_accounts(
        &self,
        scope: &Scope<'_>,
        next_token: Option<&str>,
    ) -> impl Future<Output = Result<OrgAccountsPage, AppError>> + Send;
}

/// The AWS CLI config file, changed only through `aws configure set` (ADR-0019). Real:
/// `auth::CliConfigFile`. Fakes: `FakeConfigFile` (memory) and the demo writer (a temp file).
pub trait AwsConfigFile: Send + Sync {
    /// The file the CLI reads and writes, for display. `None` when no path can be resolved.
    fn path(&self) -> Option<String>;
    /// Values of `keys` for each profile (`aws configure get`), `None` when unset. One inner
    /// vector per profile, in order.
    fn read(
        &self,
        profiles: &[String],
        keys: &[&'static str],
    ) -> impl Future<Output = Result<Vec<Vec<Option<String>>>, AppError>> + Send;
    /// Copy the file to `<path><suffix>` before a write. `Ok(None)` when there is no file yet.
    fn backup(&self, suffix: &str)
        -> impl Future<Output = Result<Option<String>, AppError>> + Send;
    /// `aws configure set <key> <value> --profile <profile>`.
    fn set(
        &self,
        profile: &str,
        key: &str,
        value: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

/// Append-only audit storage. The sink chains the entry onto the previous record.
pub trait AuditSink: Send + Sync {
    fn append(
        &self,
        entry: AuditEntry,
    ) -> impl Future<Output = Result<AuditRecord, AppError>> + Send;

    fn read_all(&self) -> impl Future<Output = Result<Vec<AuditRecord>, AppError>> + Send;
}

pub trait Clock: Send + Sync {
    fn now(&self) -> OffsetDateTime;
}

/// Whether the plugin runs in a pseudo-terminal or with piped stdio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    Pty { rows: u16, cols: u16 },
    Piped,
}

/// What the app asks the process host to start. The host adapter alone decides how this becomes
/// a command line and an environment (ADR-0005). `response` must reach the child through the
/// environment only.
pub struct PluginLaunch {
    pub mode: LaunchMode,
    pub response: Secret<String>,
    pub region: String,
    pub profile: String,
    /// The parameters given to `StartSession`, as JSON.
    pub request_json: String,
}

impl fmt::Debug for PluginLaunch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginLaunch")
            .field("mode", &self.mode)
            .field("region", &self.region)
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}

/// Output and lifecycle events of a spawned process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessEvent {
    /// One line of stdout (piped mode).
    StdoutLine(String),
    /// One line of stderr (piped mode), already redacted by the host.
    StderrLine(String),
    /// A chunk of terminal bytes (PTY mode).
    Terminal(Vec<u8>),
    /// The process ended with this exit code, if known.
    Exited(Option<i32>),
}

/// A running child. Every method is non-blocking.
pub trait ProcessHandle: Send + Sync {
    fn write(&self, data: &[u8]) -> Result<(), AppError>;
    fn resize(&self, rows: u16, cols: u16) -> Result<(), AppError>;
    /// Ask the OS to end the process. May be ignored by a misbehaving child.
    fn kill(&self) -> Result<(), AppError>;
    /// Exit code once the process has ended (`Some(None)` when the code is unknown).
    fn try_exit(&self) -> Option<Option<i32>>;
    /// Next pending event, if any.
    fn poll_event(&self) -> Option<ProcessEvent>;
}

/// Starts the Session Manager plugin. Real: `exec`. Fake: `FakeProcess`.
pub trait ProcessHost: Send + Sync {
    type Handle: ProcessHandle;
    fn spawn(&self, launch: PluginLaunch) -> Result<Self::Handle, AppError>;
}

/// Local port checks. Real: `exec`. Fake: `FakePortProbe`.
pub trait PortProbe: Send + Sync {
    /// True when nothing listens on `127.0.0.1:port` and it can be bound.
    fn is_free(&self, port: u16) -> bool;
    /// True when a TCP connect to `127.0.0.1:port` succeeds.
    fn connect(&self, port: u16) -> bool;
    /// A free local port chosen by the OS or the fake.
    fn pick_free(&self) -> Result<u16, AppError>;
}
/// Runs `<tool> --version` and returns its text output. Real: `exec`. Fake: `FakeToolProbe`.
/// Blocking, with a short timeout in the real adapter. Never downloads or installs anything.
pub trait ToolProbe: Send + Sync {
    /// `Err` when the tool is missing or cannot run. The error text is redacted.
    fn run_version(&self, tool: Tool) -> Result<String, AppError>;
}
