//! `SdkAws`: `AwsApi` over `aws-sdk-sts`, `aws-sdk-ssm` and `aws-sdk-ec2`.
use crate::errors::{map_sdk_error, map_session_error};
use aws_credential_types::provider::SharedCredentialsProvider;
use aws_credential_types::Credentials as SdkCredentials;
use aws_smithy_async::rt::sleep::{SharedAsyncSleep, TokioSleep};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::retry::RetryConfig;
use aws_smithy_types::timeout::TimeoutConfig;
use aws_types::region::Region as SdkRegion;
use aws_types::SdkConfig;
use core::domain::automation::DocOwner;
use core::domain::container::{
    EcsCluster, EcsService, EcsTask, EksAddon, EksCluster, EksFargateProfile, EksNodegroup,
};
use core::domain::database::{DbCluster, DbInstance};
use core::domain::disk::RegionVolume;
use core::domain::dns::{DnsRecord, HostedZone, ResolverEndpoint, ResolverRule, Route53Profile};
use core::domain::dynamodb::{DynamoTable, TableExtras};
use core::domain::edge::{Certificate, Distribution};
use core::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use core::domain::instance_detail::{
    AmiInfo, InstanceFacts, InstanceRecommendation, SecurityGroup, StatusChecks, SubnetInfo,
    VolumeDetail, VolumeRecommendation,
};
use core::domain::inventory::{Aggregator, CountFilter, CountGroup, ResourceCount, ResourceKey};
use core::domain::metrics::{MetricQuery, MetricSeries};
use core::domain::readiness::PingStatus;
use core::domain::s3::{Bucket, BucketDetail};
use core::domain::storage::{StorageChild, StorageFs};
use core::domain::tunnel::TunnelDocument;
use core::domain::validate::validate_node_id;
use core::error::{AppError, ErrorKind};
use core::ports::{
    AutomationDocsPage, AutomationDocument, AutomationExecution, AutomationExecutionsPage,
    AutomationStepsPage, AwsApi, CommandInfo, CommandsPage, ConfigQueryPage, DocumentInfo,
    Identity, InvocationOutput, InvocationsPage, ListAutomationExecutionsRequest,
    ListCommandsRequest, Scope, SendCommandRequest, SsmPage, StartAutomationRequest,
    StartSessionRequest, StartedSession,
};
use core::secret::Secret;
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

/// IAM actions this adapter calls. The policy test compares them with `policies/`.
/// `sts:GetCallerIdentity` needs no permission and is not listed.
pub const ACTIONS_USED: &[&str] = &[
    "ssm:DescribeInstanceInformation",
    "ec2:DescribeInstances",
    "ssm:StartSession",
    "ssm:TerminateSession",
];

const SSM_PAGE_SIZE: i32 = 50;
const EC2_MAX_IDS: usize = 100;
const MAX_ATTEMPTS: u32 = 3;
/// Attempts of the document list and describe reads, which AWS throttles at a low rate.
pub(crate) const THROTTLE_ATTEMPTS: u32 = 5;
/// `StartSession` and `TerminateSession` are never retried (docs/aws/m3-start-terminate-session.md s5).
const SESSION_ATTEMPTS: u32 = 1;
const MAX_SESSION_ID_LEN: usize = 96;
const SHELL_DOCUMENT_ERR: &str = "Unsupported session document";

/// Real implementation of the read-only AWS port.
#[derive(Clone, Default)]
pub struct SdkAws {
    http_client: Option<SharedHttpClient>,
    fast_retry: bool,
}

impl SdkAws {
    /// Production client: default HTTPS client, standard retry with the default backoff.
    pub fn new() -> Self {
        Self::default()
    }

    /// For tests: send requests through `client` (a replay client) and use a 1 ms initial backoff.
    pub fn with_http_client(client: SharedHttpClient) -> Self {
        Self {
            http_client: Some(client),
            fast_retry: true,
        }
    }

    /// Build the SDK configuration for one call. Credentials come from the scope, so a refresh is
    /// used at once and no client outlives its credentials.
    pub(crate) fn sdk_config(&self, scope: &Scope<'_>) -> SdkConfig {
        self.sdk_config_with_attempts(scope, MAX_ATTEMPTS)
    }
    /// Same as `sdk_config` with an explicit attempt budget. Session calls use one attempt.
    pub(crate) fn sdk_config_with_attempts(&self, scope: &Scope<'_>, attempts: u32) -> SdkConfig {
        self.sdk_config_with(scope, attempts, 20)
    }
    /// Read calls on rate-limited list APIs (`ListDocuments`): up to `THROTTLE_ATTEMPTS` tries
    /// with the standard exponential backoff and jitter, and an operation timeout long enough to
    /// hold the waits.
    pub(crate) fn sdk_config_throttle_aware(&self, scope: &Scope<'_>) -> SdkConfig {
        self.sdk_config_with(scope, THROTTLE_ATTEMPTS, 60)
    }
    fn sdk_config_with(&self, scope: &Scope<'_>, attempts: u32, op_timeout_secs: u64) -> SdkConfig {
        let c = scope.credentials;
        let expiry = c.expiration.map(SystemTime::from);
        let creds = SdkCredentials::new(
            c.access_key_id.expose().as_str(),
            c.secret_access_key.expose().as_str(),
            c.session_token.as_ref().map(|t| t.expose().clone()),
            expiry,
            "spiceconex",
        );
        let mut retry = RetryConfig::standard().with_max_attempts(attempts);
        if self.fast_retry {
            retry = retry.with_initial_backoff(Duration::from_millis(1));
        }
        let timeouts = TimeoutConfig::builder()
            .operation_timeout(Duration::from_secs(op_timeout_secs))
            .operation_attempt_timeout(Duration::from_secs(10))
            .connect_timeout(Duration::from_secs(5))
            .build();
        let mut builder = SdkConfig::builder()
            .behavior_version(
                aws_smithy_runtime_api::client::behavior_version::BehaviorVersion::latest(),
            )
            .region(SdkRegion::new(scope.region.as_str().to_owned()))
            .credentials_provider(SharedCredentialsProvider::new(creds))
            .retry_config(retry)
            .timeout_config(timeouts)
            .sleep_impl(SharedAsyncSleep::new(TokioSleep::new()));
        if let Some(h) = &self.http_client {
            builder = builder.http_client(h.clone());
        }
        builder.build()
    }
}

fn ping(status: Option<&aws_sdk_ssm::types::PingStatus>) -> PingStatus {
    use aws_sdk_ssm::types::PingStatus as P;
    match status {
        Some(P::Online) => PingStatus::Online,
        Some(P::ConnectionLost) => PingStatus::ConnectionLost,
        // `Inactive`, a missing value or a status added later: not reachable, never "ready".
        _ => PingStatus::Inactive,
    }
}

impl AwsApi for SdkAws {
    async fn list_automation_documents(
        &self,
        s: &Scope<'_>,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        self.do_list_automation_documents(s, owner, next_token)
            .await
    }
    async fn describe_automation_document(
        &self,
        s: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> Result<AutomationDocument, AppError> {
        self.do_describe_automation_document(s, name, version).await
    }
    async fn list_command_documents(
        &self,
        s: &Scope<'_>,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        self.do_list_documents(s, "Command", owner, next_token)
            .await
    }
    async fn describe_command_document(
        &self,
        s: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> Result<AutomationDocument, AppError> {
        self.do_describe_document_schema(s, name, version).await
    }
    async fn start_automation_execution(
        &self,
        s: &Scope<'_>,
        r: &StartAutomationRequest,
    ) -> Result<String, AppError> {
        self.do_start_automation_execution(s, r).await
    }
    async fn get_automation_execution(
        &self,
        s: &Scope<'_>,
        execution_id: &str,
    ) -> Result<AutomationExecution, AppError> {
        self.do_get_automation_execution(s, execution_id).await
    }
    async fn describe_automation_step_executions(
        &self,
        s: &Scope<'_>,
        execution_id: &str,
        next_token: Option<&str>,
    ) -> Result<AutomationStepsPage, AppError> {
        self.do_describe_automation_step_executions(s, execution_id, next_token)
            .await
    }
    async fn list_automation_executions(
        &self,
        s: &Scope<'_>,
        r: &ListAutomationExecutionsRequest,
    ) -> Result<AutomationExecutionsPage, AppError> {
        self.do_list_automation_executions(s, r).await
    }
    async fn stop_automation_execution(
        &self,
        s: &Scope<'_>,
        execution_id: &str,
    ) -> Result<(), AppError> {
        self.do_stop_automation_execution(s, execution_id).await
    }
    async fn describe_config_aggregators(
        &self,
        s: &Scope<'_>,
    ) -> Result<Vec<Aggregator>, AppError> {
        self.do_describe_config_aggregators(s).await
    }
    async fn aggregate_resource_counts(
        &self,
        s: &Scope<'_>,
        aggregator: &str,
        group: CountGroup,
        filter: &CountFilter,
    ) -> Result<Vec<ResourceCount>, AppError> {
        self.do_aggregate_resource_counts(s, aggregator, group, filter)
            .await
    }
    async fn select_aggregate_resource_config(
        &self,
        s: &Scope<'_>,
        aggregator: &str,
        query: &str,
        limit: u32,
        next_token: Option<&str>,
    ) -> Result<ConfigQueryPage, AppError> {
        self.do_select_aggregate_resource_config(s, aggregator, query, limit, next_token)
            .await
    }
    async fn get_aggregate_resource_config(
        &self,
        s: &Scope<'_>,
        aggregator: &str,
        key: &ResourceKey,
    ) -> Result<serde_json::Value, AppError> {
        self.do_get_aggregate_resource_config(s, aggregator, key)
            .await
    }
    async fn list_ecs_clusters(&self, s: &Scope<'_>) -> Result<Vec<EcsCluster>, AppError> {
        self.do_list_ecs_clusters(s).await
    }

    async fn list_ecs_services(
        &self,
        s: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EcsService>, AppError> {
        self.do_list_ecs_services(s, cluster).await
    }

    async fn list_ecs_tasks(
        &self,
        s: &Scope<'_>,
        cluster: &str,
        service: &str,
    ) -> Result<Vec<EcsTask>, AppError> {
        self.do_list_ecs_tasks(s, cluster, service).await
    }

    async fn list_eks_clusters(&self, s: &Scope<'_>) -> Result<Vec<EksCluster>, AppError> {
        self.do_list_eks_clusters(s).await
    }

    async fn list_eks_nodegroups(
        &self,
        s: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EksNodegroup>, AppError> {
        self.do_list_eks_nodegroups(s, cluster).await
    }

    async fn list_eks_fargate_profiles(
        &self,
        s: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EksFargateProfile>, AppError> {
        self.do_list_eks_fargate_profiles(s, cluster).await
    }

    async fn list_eks_addons(
        &self,
        s: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EksAddon>, AppError> {
        self.do_list_eks_addons(s, cluster).await
    }
    async fn list_hosted_zones(&self, s: &Scope<'_>) -> Result<Vec<HostedZone>, AppError> {
        self.do_list_hosted_zones(s).await
    }

    async fn get_hosted_zone_vpcs(
        &self,
        s: &Scope<'_>,
        zone_id: &str,
    ) -> Result<Vec<String>, AppError> {
        self.do_get_hosted_zone_vpcs(s, zone_id).await
    }

    async fn list_record_sets(
        &self,
        s: &Scope<'_>,
        zone_id: &str,
    ) -> Result<Vec<DnsRecord>, AppError> {
        self.do_list_record_sets(s, zone_id).await
    }

    async fn list_route53_profiles(&self, s: &Scope<'_>) -> Result<Vec<Route53Profile>, AppError> {
        self.do_list_route53_profiles(s).await
    }

    async fn list_resolver_rules(&self, s: &Scope<'_>) -> Result<Vec<ResolverRule>, AppError> {
        self.do_list_resolver_rules(s).await
    }

    async fn list_resolver_endpoints(
        &self,
        s: &Scope<'_>,
    ) -> Result<Vec<ResolverEndpoint>, AppError> {
        self.do_list_resolver_endpoints(s).await
    }
    async fn describe_efs_file_systems(&self, s: &Scope<'_>) -> Result<Vec<StorageFs>, AppError> {
        self.do_describe_efs_file_systems(s).await
    }
    async fn describe_fsx_file_systems(&self, s: &Scope<'_>) -> Result<Vec<StorageFs>, AppError> {
        self.do_describe_fsx_file_systems(s).await
    }
    async fn describe_efs_mount_targets(
        &self,
        s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.do_describe_efs_mount_targets(s, fs_id).await
    }
    async fn describe_efs_access_points(
        &self,
        s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.do_describe_efs_access_points(s, fs_id).await
    }
    async fn describe_fsx_volumes(
        &self,
        s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.do_describe_fsx_volumes(s, fs_id).await
    }
    async fn describe_fsx_svms(
        &self,
        s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.do_describe_fsx_svms(s, fs_id).await
    }
    async fn describe_db_instances(&self, s: &Scope<'_>) -> Result<Vec<DbInstance>, AppError> {
        self.do_describe_db_instances(s).await
    }
    async fn describe_db_clusters(&self, s: &Scope<'_>) -> Result<Vec<DbCluster>, AppError> {
        self.do_describe_db_clusters(s).await
    }
    async fn describe_volumes(
        &self,
        s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<core::domain::disk::Volume>, AppError> {
        self.do_describe_volumes(s, instance_id).await
    }
    async fn describe_instance_facts(
        &self,
        s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Option<InstanceFacts>, AppError> {
        self.do_describe_instance_facts(s, instance_id).await
    }
    async fn describe_image(
        &self,
        s: &Scope<'_>,
        image_id: &str,
    ) -> Result<Option<AmiInfo>, AppError> {
        self.do_describe_image(s, image_id).await
    }
    async fn describe_instance_volumes(
        &self,
        s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<VolumeDetail>, AppError> {
        self.do_describe_instance_volumes(s, instance_id).await
    }
    async fn describe_security_groups(
        &self,
        s: &Scope<'_>,
        group_ids: &[String],
    ) -> Result<Vec<SecurityGroup>, AppError> {
        self.do_describe_security_groups(s, group_ids).await
    }
    async fn describe_subnets(
        &self,
        s: &Scope<'_>,
        subnet_ids: &[String],
    ) -> Result<Vec<SubnetInfo>, AppError> {
        self.do_describe_subnets(s, subnet_ids).await
    }
    async fn describe_instance_addresses(
        &self,
        s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<String>, AppError> {
        self.do_describe_instance_addresses(s, instance_id).await
    }
    async fn describe_instance_status(
        &self,
        s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Option<StatusChecks>, AppError> {
        self.do_describe_instance_status(s, instance_id).await
    }
    async fn get_instance_recommendation(
        &self,
        s: &Scope<'_>,
        instance_arn: &str,
    ) -> Result<Option<InstanceRecommendation>, AppError> {
        self.do_get_instance_recommendation(s, instance_arn).await
    }
    async fn get_volume_recommendations(
        &self,
        s: &Scope<'_>,
        volume_arns: &[String],
    ) -> Result<Vec<VolumeRecommendation>, AppError> {
        self.do_get_volume_recommendations(s, volume_arns).await
    }
    async fn list_cloudfront_distributions(
        &self,
        s: &Scope<'_>,
    ) -> Result<Vec<Distribution>, AppError> {
        self.do_list_cloudfront_distributions(s).await
    }
    async fn list_acm_certificates(
        &self,
        s: &Scope<'_>,
        region: &str,
    ) -> Result<Vec<Certificate>, AppError> {
        self.do_list_acm_certificates(s, region).await
    }
    async fn list_dynamodb_tables(&self, s: &Scope<'_>) -> Result<Vec<String>, AppError> {
        self.do_list_dynamodb_tables(s).await
    }
    async fn describe_dynamodb_table(
        &self,
        s: &Scope<'_>,
        name: &str,
    ) -> Result<DynamoTable, AppError> {
        self.do_describe_dynamodb_table(s, name).await
    }
    async fn dynamodb_table_extras(
        &self,
        s: &Scope<'_>,
        name: &str,
        arn: Option<&str>,
    ) -> Result<TableExtras, AppError> {
        self.do_dynamodb_table_extras(s, name, arn).await
    }
    async fn list_s3_buckets(&self, s: &Scope<'_>) -> Result<Vec<Bucket>, AppError> {
        self.do_list_s3_buckets(s).await
    }
    async fn s3_bucket_region(&self, s: &Scope<'_>, name: &str) -> Result<String, AppError> {
        self.do_s3_bucket_region(s, name).await
    }
    async fn s3_bucket_detail(
        &self,
        s: &Scope<'_>,
        region: &str,
        name: &str,
    ) -> Result<BucketDetail, AppError> {
        self.do_s3_bucket_detail(s, region, name).await
    }
    async fn get_metric_data(
        &self,
        s: &Scope<'_>,
        region: &str,
        queries: &[MetricQuery],
        start: i64,
        end: i64,
        period: u32,
    ) -> Result<Vec<MetricSeries>, AppError> {
        self.do_get_metric_data(s, region, queries, start, end, period)
            .await
    }
    async fn describe_acm_certificate(
        &self,
        s: &Scope<'_>,
        region: &str,
        arn: &str,
    ) -> Result<Certificate, AppError> {
        self.do_describe_acm_certificate(s, region, arn).await
    }
    async fn describe_region_volumes(&self, s: &Scope<'_>) -> Result<Vec<RegionVolume>, AppError> {
        self.do_describe_region_volumes(s).await
    }
    async fn put_dashboard(&self, s: &Scope<'_>, name: &str, body: &str) -> Result<(), AppError> {
        self.do_put_dashboard(s, name, body).await
    }
    async fn delete_dashboard(&self, s: &Scope<'_>, name: &str) -> Result<(), AppError> {
        self.do_delete_dashboard(s, name).await
    }
    async fn describe_document(&self, s: &Scope<'_>, name: &str) -> Result<DocumentInfo, AppError> {
        self.do_describe_document(s, name).await
    }
    async fn send_command(
        &self,
        s: &Scope<'_>,
        r: &SendCommandRequest,
    ) -> Result<CommandInfo, AppError> {
        self.do_send_command(s, r).await
    }
    async fn list_commands(
        &self,
        s: &Scope<'_>,
        r: &ListCommandsRequest,
    ) -> Result<CommandsPage, AppError> {
        self.do_list_commands(s, r).await
    }
    async fn list_command_invocations(
        &self,
        s: &Scope<'_>,
        command_id: &str,
        page_token: Option<&str>,
    ) -> Result<InvocationsPage, AppError> {
        self.do_list_command_invocations(s, command_id, page_token)
            .await
    }
    async fn get_command_invocation(
        &self,
        s: &Scope<'_>,
        command_id: &str,
        instance_id: &str,
    ) -> Result<InvocationOutput, AppError> {
        self.do_get_command_invocation(s, command_id, instance_id)
            .await
    }
    async fn cancel_command(
        &self,
        s: &Scope<'_>,
        command_id: &str,
        instance_ids: Option<&[String]>,
    ) -> Result<(), AppError> {
        self.do_cancel_command(s, command_id, instance_ids).await
    }
    async fn start_session(
        &self,
        scope: &Scope<'_>,
        request: &StartSessionRequest,
    ) -> Result<StartedSession, AppError> {
        validate_node_id(&request.target)?;
        if let Some(doc) = &request.document {
            let known = [
                TunnelDocument::PortForward.name(),
                TunnelDocument::PortForwardToRemoteHost.name(),
            ];
            if !known.contains(&doc.as_str()) {
                return Err(AppError::validation(SHELL_DOCUMENT_ERR));
            }
        }
        let client =
            aws_sdk_ssm::Client::new(&self.sdk_config_with_attempts(scope, SESSION_ATTEMPTS));
        let out = client
            .start_session()
            .target(&request.target)
            .set_document_name(request.document.clone())
            .set_parameters(
                (!request.parameters.is_empty())
                    .then(|| request.parameters.clone().into_iter().collect()),
            )
            .reason(&request.reason)
            .send()
            .await
            .map_err(|e| map_session_error("ssm:StartSession", &e))?;
        match (out.session_id(), out.stream_url(), out.token_value()) {
            (Some(id), Some(url), Some(token)) if !id.is_empty() => {
                // The adapter owns the plugin payload shape (docs/aws contract s2). The JSON goes
                // straight into a `Secret`: it is never logged, audited or put in an error.
                let json = serde_json::json!({
                    "SessionId": id,
                    "StreamUrl": url,
                    "TokenValue": token,
                });
                Ok(StartedSession {
                    session_id: id.to_owned(),
                    response: Secret::new(json.to_string()),
                })
            }
            _ => Err(AppError::new(
                ErrorKind::Internal,
                "Unexpected response from AWS",
                "StartSession response lacked SessionId, StreamUrl or TokenValue",
                false,
            )),
        }
    }
    async fn terminate_session(&self, scope: &Scope<'_>, session_id: &str) -> Result<(), AppError> {
        if session_id.is_empty() || session_id.len() > MAX_SESSION_ID_LEN {
            return Err(AppError::validation("Invalid session ID"));
        }
        let client =
            aws_sdk_ssm::Client::new(&self.sdk_config_with_attempts(scope, SESSION_ATTEMPTS));
        client
            .terminate_session()
            .session_id(session_id)
            .send()
            .await
            .map_err(|e| map_session_error("ssm:TerminateSession", &e))?;
        Ok(())
    }
    async fn caller_identity(&self, scope: &Scope<'_>) -> Result<Identity, AppError> {
        let client = aws_sdk_sts::Client::new(&self.sdk_config(scope));
        let out = client
            .get_caller_identity()
            .send()
            .await
            .map_err(|e| map_sdk_error("sts:GetCallerIdentity", &e))?;
        match (out.account(), out.arn()) {
            (Some(account), Some(arn)) => Ok(Identity {
                account_id: account.to_owned(),
                principal_arn: arn.to_owned(),
            }),
            _ => Err(AppError::network("GetCallerIdentity returned no identity")),
        }
    }

    async fn describe_instance_information(
        &self,
        scope: &Scope<'_>,
        page_token: Option<&str>,
    ) -> Result<SsmPage, AppError> {
        let client = aws_sdk_ssm::Client::new(&self.sdk_config(scope));
        let out = client
            .describe_instance_information()
            .max_results(SSM_PAGE_SIZE)
            .set_next_token(page_token.map(str::to_owned))
            .send()
            .await
            .map_err(|e| map_sdk_error("ssm:DescribeInstanceInformation", &e))?;
        let items = out
            .instance_information_list()
            .iter()
            .filter_map(|i| {
                Some(SsmInstance {
                    id: i.instance_id()?.to_owned(),
                    ping: ping(i.ping_status()),
                    agent_version: i.agent_version().map(str::to_owned),
                    platform: i.platform_name().map(str::to_owned),
                    computer_name: i.computer_name().map(str::to_owned),
                    ip_address: i.ip_address().map(str::to_owned),
                    last_ping: i.last_ping_date_time().and_then(unix_secs),
                    platform_type: i.platform_type().map(|p| p.as_str().to_owned()),
                })
            })
            .collect();
        Ok(SsmPage {
            items,
            next_token: out.next_token().map(str::to_owned),
        })
    }

    async fn describe_instances(
        &self,
        scope: &Scope<'_>,
        instance_ids: &[String],
    ) -> Result<Vec<Ec2Instance>, AppError> {
        if instance_ids.len() > EC2_MAX_IDS {
            return Err(AppError::validation("At most 100 instance IDs per request"));
        }
        let client = aws_sdk_ec2::Client::new(&self.sdk_config(scope));
        let mut found = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let out = client
                .describe_instances()
                .set_instance_ids((!instance_ids.is_empty()).then(|| instance_ids.to_vec()))
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("ec2:DescribeInstances", &e))?;
            for instance in out.reservations().iter().flat_map(|r| r.instances()) {
                let Some(id) = instance.instance_id() else {
                    continue;
                };
                let tags: BTreeMap<String, String> = instance
                    .tags()
                    .iter()
                    .filter_map(|t| {
                        Some((
                            t.key()?.to_owned(),
                            t.value().unwrap_or_default().to_owned(),
                        ))
                    })
                    .collect();
                found.push(Ec2Instance {
                    id: id.to_owned(),
                    state: instance
                        .state()
                        .and_then(|s| s.name())
                        .map_or("unknown", |n| n.as_str())
                        .to_owned(),
                    private_ip: instance.private_ip_address().map(str::to_owned),
                    tags,
                    instance_profile: instance
                        .iam_instance_profile()
                        .and_then(|p| p.arn())
                        .and_then(profile_name),
                    state_reason: instance.state_transition_reason().map(str::to_owned),
                    launch_time: instance.launch_time().and_then(unix_secs),
                });
            }
            token = out.next_token().map(str::to_owned);
            if token.is_none() {
                return Ok(found);
            }
        }
    }
}

/// Latest timestamp kept (year 2100). Anything outside 0 to this is dropped as unusable.
const MAX_UNIX_SECS: i64 = 4_102_444_800;

/// SDK timestamp to Unix seconds. Out-of-range values become None (a field is data, not an error).
fn unix_secs(t: &aws_smithy_types::DateTime) -> Option<i64> {
    let s = t.secs();
    (0..=MAX_UNIX_SECS).contains(&s).then_some(s)
}

/// Instance profile ARN reduced to the name after the last /. No / or an empty name gives None,
/// so the account ID of the profile never reaches the diagnosis.
fn profile_name(arn: &str) -> Option<String> {
    let (_, name) = arn.rsplit_once('/')?;
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod b3_tests {
    use super::profile_name;

    #[test]
    fn profile_arn_is_reduced_to_the_name() {
        let arn = "arn:aws:iam::123456789012:instance-profile/path/web-role";
        assert_eq!(profile_name(arn).as_deref(), Some("web-role"));
        assert_eq!(profile_name("no-slash"), None);
        assert_eq!(
            profile_name("arn:aws:iam::123456789012:instance-profile/"),
            None
        );
        assert_eq!(profile_name(""), None);
    }
}
