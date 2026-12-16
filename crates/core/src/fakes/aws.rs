use super::automation::{demo_automation, AutomationState};
use super::containers::{demo_containers, ContainerState};
use super::data_stores::{
    demo_bucket_detail, demo_bucket_region, demo_buckets, demo_table_extras, demo_tables,
    DataStoreState,
};
use super::detail::{
    demo_addresses, demo_certificates, demo_distributions, demo_facts, demo_groups, demo_image,
    demo_recommendation, demo_status, demo_subnets, demo_volume_details,
    demo_volume_recommendations, DetailState, EdgeState,
};
use super::inventory::{demo_inventory, FakeResource, InventoryState};
use super::lock;
use crate::domain::automation::DocOwner;
use crate::domain::container::{
    EcsCluster, EcsService, EcsTask, EksAddon, EksCluster, EksFargateProfile, EksNodegroup,
};
use crate::domain::context::GenerationGate;
use crate::domain::database::{ClusterMember, DbCluster, DbInstance};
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
use crate::domain::readiness::PingStatus;
use crate::domain::s3::{Bucket, BucketDetail};
use crate::domain::storage::{StorageChild, StorageFs, StorageService};
use crate::error::{AppError, ErrorKind};
use crate::ports::{
    AutomationDocsPage, AutomationDocument, AutomationExecution, AutomationExecutionsPage,
    AutomationStepsPage, AwsApi, CommandInfo, CommandsPage, ConfigQueryPage, DocumentInfo,
    Identity, InvocationInfo, InvocationOutput, InvocationsPage, ListAutomationExecutionsRequest,
    ListCommandsRequest, Scope, SendCommandRequest, SsmPage, StartAutomationRequest,
    StartSessionRequest, StartedSession,
};
use crate::secret::Secret;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::task::{Context as TaskContext, Poll};

/// Number of calls per operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallCounts {
    pub identity: usize,
    pub ssm: usize,
    pub ec2: usize,
    pub start_session: usize,
    pub terminate_session: usize,
}

/// Run Command operations of `FakeAws`, for error injection and counting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecOp {
    DescribeDocument,
    SendCommand,
    ListCommands,
    ListInvocations,
    GetInvocation,
    CancelCommand,
}

/// Number of Run Command calls per operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExecCallCounts {
    pub describe_document: usize,
    pub send_command: usize,
    pub list_commands: usize,
    pub list_command_invocations: usize,
    pub get_command_invocation: usize,
    pub cancel_command: usize,
}

/// Scripted Run Command state of `FakeAws`.
#[derive(Default)]
struct ExecState {
    documents: BTreeMap<String, DocumentInfo>,
    errors: BTreeMap<u8, AppError>,
    counts: ExecCallCounts,
    send_requests: Vec<SendCommandRequest>,
    cancel_requests: Vec<(String, Option<Vec<String>>)>,
    commands: Vec<CommandInfo>,
    cmd_instances: BTreeMap<String, Vec<String>>,
    /// Status and details of every command and, unless overridden, of every node.
    status: (String, String),
    node_status: BTreeMap<String, (String, String)>,
    /// Pages served for `ListCommands` without a command ID (find). Token is the next index.
    find_pages: Vec<Vec<CommandInfo>>,
    /// Every list call without a command ID returns an empty page and a token, forever.
    endless: bool,
    /// Every `ListCommandInvocations` page carries a token, forever.
    endless_invocations: bool,
    stdout: String,
    stderr: String,
    advance_on_send: Option<GenerationGate>,
    /// Demo mode: a command is InProgress for its first two polls, then Success, or
    /// Cancelled once a cancel request arrived. Off in tests, which script the status.
    demo_script: bool,
    polls: BTreeMap<String, u32>,
    cancelled: BTreeSet<String>,
    /// Demo mode: the command text of each command, to script connectivity output.
    cmd_text: BTreeMap<String, String>,
    /// Past commands of the account (history). Served by `list_commands` with the sent ones.
    history: Vec<HistoryRun>,
}
/// A past command with the output of each of its nodes, for the history tests and the demo.
#[derive(Debug, Clone)]
pub struct HistoryRun {
    pub info: CommandInfo,
    /// `(instance id, status, details, stdout, stderr)`.
    pub nodes: Vec<(String, String, String, String, String)>,
}
impl ExecState {
    fn history_run(&self, command_id: &str) -> Option<&HistoryRun> {
        self.history
            .iter()
            .find(|h| h.info.command_id == command_id)
    }
}

impl ExecState {
    /// Demo mode: scripted output of a connectivity command. The node's position among the
    /// command's targets picks the story: mixed results, all OK, tool missing.
    fn demo_connectivity_output(&self, command_id: &str, instance_id: &str) -> Option<String> {
        use crate::domain::connectivity::decode_payload;
        if !self.demo_script {
            return None;
        }
        let text = self.cmd_text.get(command_id)?;
        let data = text
            .lines()
            .next()?
            .strip_prefix("DATA='")?
            .strip_suffix('\'')?;
        let rows = decode_payload(data)?;
        let pos = self
            .cmd_instances
            .get(command_id)?
            .iter()
            .position(|i| i == instance_id)?;
        if pos % 3 == 2 {
            return Some("SCX1|TOOL|none\n".to_owned());
        }
        let mixed = ["OK", "REFUSED", "TIMEOUT", "UNREACHABLE", "UNKNOWN|x2"];
        let mut out = "SCX1|TOOL|nc\n".to_owned();
        for i in 0..rows.len() {
            let kind = if pos % 3 == 0 {
                mixed[i % mixed.len()]
            } else {
                "OK"
            };
            out.push_str(&format!("SCX1|{i}|{kind}\n"));
        }
        Some(out)
    }
    /// Status and details of command_id under the demo script.
    fn scripted(&self, command_id: &str) -> Option<(String, String)> {
        if !self.demo_script {
            return None;
        }
        let s = if self.cancelled.contains(command_id) {
            "Cancelled"
        } else if self.polls.get(command_id).copied().unwrap_or(0) <= 2 {
            "InProgress"
        } else {
            "Success"
        };
        Some((s.to_owned(), s.to_owned()))
    }
}

/// Demo history (read-only): a patch baseline run on three nodes (success, failed, in progress),
/// an older scan, a connectivity check and a command another tool sent.
fn demo_history(ids: &[String]) -> Vec<HistoryRun> {
    if ids.len() < 3 {
        return Vec::new();
    }
    let now = time::OffsetDateTime::now_utc();
    let cmd = |n: u32| format!("5a0c0de0-0000-4000-8000-{n:012}");
    let node = |i: usize, status: &str, out: &str, err: &str| {
        (
            ids[i].clone(),
            status.to_owned(),
            status.to_owned(),
            out.to_owned(),
            err.to_owned(),
        )
    };
    let params = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), vec![(*v).to_owned()]))
            .collect::<BTreeMap<_, _>>()
    };
    let mk = |n: u32, doc: &str, status: &str, ago: i64, comment: &str, p, done, err| CommandInfo {
        command_id: cmd(n),
        status: status.to_owned(),
        status_details: status.to_owned(),
        comment: comment.to_owned(),
        target_count: 3,
        completed_count: done,
        error_count: err,
        delivery_timed_out_count: 0,
        document_name: doc.to_owned(),
        requested_at: Some(now - time::Duration::minutes(ago)),
        parameters: p,
    };
    vec![
        HistoryRun {
            info: mk(
                1,
                "AWS-RunPatchBaseline",
                "InProgress",
                4,
                "spiceconex:9f3a1c2b",
                params(&[("Operation", "Install"), ("RebootOption", "RebootIfNeeded")]),
                2,
                1,
            ),
            nodes: vec![
                node(
                    0,
                    "Success",
                    "Operation: Install\nInstalledCount: 9\nMissingCount: 0\nFailedCount: 0\nRebootOption: RebootIfNeeded\n",
                    "",
                ),
                node(
                    1,
                    "Failed",
                    "Operation: Install\nInstalledCount: 4\nMissingCount: 2\nFailedCount: 3\nRebootOption: RebootIfNeeded\n",
                    "Patch KB5031356 failed with code 0x80070643\n",
                ),
                node(
                    2,
                    "InProgress",
                    "Operation: Install\nScanning for applicable patches...\n",
                    "",
                ),
            ],
        },
        HistoryRun {
            info: mk(
                2,
                "AWS-RunPatchBaseline",
                "Success",
                26 * 60,
                "spiceconex:77d0be11",
                params(&[("Operation", "Scan"), ("RebootOption", "NoReboot")]),
                3,
                0,
            ),
            nodes: (0..3)
                .map(|i| {
                    node(
                        i,
                        "Success",
                        "Operation: Scan\nInstalledCount: 120\nMissingCount: 5\nFailedCount: 0\nRebootOption: NoReboot\n",
                        "",
                    )
                })
                .collect(),
        },
        HistoryRun {
            info: mk(
                3,
                "AWS-RunShellScript",
                "Success",
                90,
                "spiceconex:c01d5eed",
                params(&[("commands", "echo connectivity")]),
                3,
                0,
            ),
            nodes: (0..3)
                .map(|i| node(i, "Success", "SCX1|TOOL|nc\nSCX1|0|OK\n", ""))
                .collect(),
        },
        HistoryRun {
            info: mk(
                4,
                "AWS-UpdateSSMAgent",
                "Failed",
                3 * 24 * 60,
                "nightly agent update",
                BTreeMap::new(),
                3,
                2,
            ),
            nodes: vec![
                node(0, "Success", "Updated to 3.3.808.0\n", ""),
                node(1, "Failed", "", "Agent update failed\n"),
                node(2, "Failed", "", "Agent update failed\n"),
            ],
        },
    ]
}
fn doc(name: &str, platform: &str) -> DocumentInfo {
    DocumentInfo {
        name: name.to_owned(),
        version: "7".to_owned(),
        hash: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        hash_type: "Sha256".to_owned(),
        document_type: "Command".to_owned(),
        owner: "Amazon".to_owned(),
        status: "Active".to_owned(),
        platform_types: vec![platform.to_owned()],
        parameter_names: ["commands", "workingDirectory", "executionTimeout"]
            .map(str::to_owned)
            .to_vec(),
    }
}

/// Disk state of `FakeAws` (M9): volumes per instance, saved dashboards, error injection.
#[derive(Default)]
struct DiskState {
    volumes: BTreeMap<String, Vec<Volume>>,
    /// Demo mode: an instance without scripted volumes gets a root gp3 and a data io2 volume.
    demo_volumes: bool,
    dashboards: BTreeMap<String, String>,
    errors: BTreeMap<&'static str, AppError>,
    /// Calls per operation: `describe_volumes`, `put_dashboard`, `delete_dashboard`.
    calls: BTreeMap<&'static str, usize>,
}

/// A region listing row for a fake volume: named after its device, encrypted unless it is gp2.
fn region_volume(volume: Volume, instance: Option<&str>) -> RegionVolume {
    RegionVolume {
        name: volume.device.as_ref().map(|d| format!("data {d}")),
        availability_zone: "eu-west-1a".to_owned(),
        encrypted: volume.volume_type != "gp2",
        instance_ids: instance.map(|i| vec![i.to_owned()]).unwrap_or_default(),
        created: Some("2026-01-01T00:00:00Z".to_owned()),
        volume,
    }
}
fn demo_volume_set(instance_id: &str) -> Vec<Volume> {
    let hex = instance_id.strip_prefix("i-").unwrap_or(instance_id);
    let tail = hex.get(1..).unwrap_or_default();
    vec![
        Volume {
            id: format!("vol-0{tail}"),
            device: Some("/dev/xvda".to_owned()),
            size_gib: 30,
            volume_type: "gp3".to_owned(),
            iops: Some(3000),
            throughput_mibps: Some(125),
            state: "in-use".to_owned(),
        },
        Volume {
            id: format!("vol-1{tail}"),
            device: Some("/dev/sdf".to_owned()),
            size_gib: 200,
            volume_type: "io2".to_owned(),
            iops: Some(6000),
            throughput_mibps: None,
            state: "in-use".to_owned(),
        },
        Volume {
            id: format!("vol-2{tail}"),
            device: Some("/dev/sdg".to_owned()),
            size_gib: 500,
            volume_type: "gp2".to_owned(),
            iops: Some(1500),
            throughput_mibps: None,
            state: "in-use".to_owned(),
        },
    ]
}

/// Database state of `FakeAws` (M10): scripted instances and clusters, error injection.
#[derive(Default)]
struct DbState {
    instances: Vec<DbInstance>,
    clusters: Vec<DbCluster>,
    instances_error: Option<AppError>,
    clusters_error: Option<AppError>,
}

fn demo_db(id: &str, engine: &str, version: &str, class: &str, port: u16) -> DbInstance {
    DbInstance {
        identifier: id.to_owned(),
        engine: engine.to_owned(),
        engine_version: version.to_owned(),
        status: "available".to_owned(),
        class: class.to_owned(),
        storage_type: Some("gp3".to_owned()),
        endpoint: Some(format!("{id}.demo.eu-west-1.rds.example.test")),
        port: Some(port),
        availability_zone: Some("eu-west-1a".to_owned()),
        vpc_id: Some("vpc-0demo0000000000a".to_owned()),
        subnet_group: Some("demo-subnets".to_owned()),
        security_groups: vec!["sg-0demo0000000000a".to_owned()],
        parameter_group: Some(format!("default.{engine}")),
        backup_retention_days: Some(7),
        maintenance_window: Some("sun:03:00-sun:04:00".to_owned()),
        encrypted: true,
        tags: vec!["env=demo".to_owned()],
        ..DbInstance::default()
    }
}

fn demo_databases() -> (Vec<DbInstance>, Vec<DbCluster>) {
    let mut pg = demo_db("orders-pg", "postgres", "16.3", "db.m6g.large", 5432);
    pg.multi_az = true;
    pg.allocated_gib = Some(200);
    pg.iops = Some(3000);
    pg.throughput_mibps = Some(125);
    pg.deletion_protection = true;
    let mut my = demo_db("reports-mysql", "mysql", "8.0.36", "db.t3.medium", 3306);
    my.allocated_gib = Some(50);
    my.backup_retention_days = Some(1);
    let mut writer = demo_db(
        "aurora-demo-1",
        "aurora-postgresql",
        "15.4",
        "db.r6g.large",
        5432,
    );
    writer.cluster_id = Some("aurora-demo".to_owned());
    writer.storage_type = Some("aurora".to_owned());
    writer.endpoint = Some("aurora-demo-1.demo.eu-west-1.rds.example.test".to_owned());
    let mut reader = writer.clone();
    reader.identifier = "aurora-demo-2".to_owned();
    reader.endpoint = Some("aurora-demo-2.demo.eu-west-1.rds.example.test".to_owned());
    let cluster = DbCluster {
        identifier: "aurora-demo".to_owned(),
        engine: "aurora-postgresql".to_owned(),
        engine_version: "15.4".to_owned(),
        engine_mode: Some("provisioned".to_owned()),
        status: "available".to_owned(),
        endpoint: Some("aurora-demo.cluster-demo.eu-west-1.rds.example.test".to_owned()),
        reader_endpoint: Some("aurora-demo.cluster-ro-demo.eu-west-1.rds.example.test".to_owned()),
        port: Some(5432),
        multi_az: true,
        storage_type: Some("aurora".to_owned()),
        vpc_id: Some("vpc-0demo0000000000a".to_owned()),
        subnet_group: Some("demo-subnets".to_owned()),
        security_groups: vec!["sg-0demo0000000000a".to_owned()],
        parameter_group: Some("default.aurora-postgresql15".to_owned()),
        backup_retention_days: Some(14),
        maintenance_window: Some("mon:02:00-mon:03:00".to_owned()),
        deletion_protection: true,
        encrypted: true,
        members: vec![
            ClusterMember {
                identifier: "aurora-demo-1".to_owned(),
                is_writer: true,
            },
            ClusterMember {
                identifier: "aurora-demo-2".to_owned(),
                is_writer: false,
            },
        ],
        tags: vec!["env=demo".to_owned()],
        ..DbCluster::default()
    };
    (vec![pg, my, writer, reader], vec![cluster])
}

/// Storage state of `FakeAws` (M11): scripted file systems and detail children, error injection
/// keyed by IAM action name.
#[derive(Default)]
struct StorageState {
    efs: Vec<StorageFs>,
    fsx: Vec<StorageFs>,
    /// `(file system id, child)`. The child kind routes it to the call that returns it.
    children: Vec<(String, StorageChild)>,
    errors: Vec<(String, AppError)>,
}

impl StorageState {
    fn fail(&self, action: &str) -> Option<AppError> {
        self.errors
            .iter()
            .find(|(a, _)| a == action)
            .map(|(_, e)| e.clone())
    }
    fn kids(&self, fs_id: &str, kind: &str) -> Vec<StorageChild> {
        self.children
            .iter()
            .filter(|(id, c)| id == fs_id && c.kind == kind)
            .map(|(_, c)| c.clone())
            .collect()
    }
}

fn demo_fs(service: StorageService, id: &str, name: &str, t: &str) -> StorageFs {
    StorageFs {
        service,
        id: id.to_owned(),
        name: Some(name.to_owned()),
        fs_type: t.to_owned(),
        lifecycle: "available".to_owned(),
        vpc_id: Some("vpc-0demo0000000000a".to_owned()),
        subnet_ids: vec!["subnet-0demo000000000a1".to_owned()],
        encrypted: true,
        created: Some("2026-03-01T09:30:00Z".to_owned()),
        tags: vec!["env=demo".to_owned()],
        ..StorageFs::default()
    }
}

fn demo_child(kind: &str, id: &str, name: &str, details: &[&str]) -> StorageChild {
    StorageChild {
        kind: kind.to_owned(),
        id: id.to_owned(),
        name: Some(name.to_owned()),
        status: Some("available".to_owned()),
        details: details.iter().map(|d| (*d).to_owned()).collect(),
    }
}

/// Route 53 state of `FakeAws` (M12): scripted zones, records and regional lists, error injection
/// keyed by IAM action name.
#[derive(Default)]
struct DnsState {
    zones: Vec<HostedZone>,
    records: Vec<DnsRecord>,
    profiles: Vec<Route53Profile>,
    rules: Vec<ResolverRule>,
    endpoints: Vec<ResolverEndpoint>,
    errors: Vec<(String, AppError)>,
}

impl DnsState {
    fn fail(&self, action: &str) -> Option<AppError> {
        self.errors
            .iter()
            .find(|(a, _)| a == action)
            .map(|(_, e)| e.clone())
    }
}

fn demo_zone(id: &str, name: &str, private: bool, count: u64, comment: &str) -> HostedZone {
    HostedZone {
        id: id.to_owned(),
        name: name.to_owned(),
        private,
        record_count: Some(count),
        comment: Some(comment.to_owned()),
        linked_service: None,
    }
}

fn demo_record(name: &str, rtype: &str, ttl: Option<u32>, values: &[&str]) -> DnsRecord {
    DnsRecord {
        name: name.to_owned(),
        rtype: rtype.to_owned(),
        ttl,
        values: values.iter().map(|v| (*v).to_owned()).collect(),
        ..DnsRecord::default()
    }
}

fn demo_dns() -> DnsState {
    let zones = vec![
        demo_zone(
            "Z0DEMOPRIVATE01",
            "corp.example.test.",
            true,
            9,
            "Internal names",
        ),
        demo_zone("Z0DEMOPRIVATE02", "db.example.test.", true, 3, "Databases"),
        demo_zone("Z0DEMOPUBLIC001", "example.test.", false, 5, "Public site"),
    ];
    let mut alias = demo_record("app.corp.example.test.", "A", None, &[]);
    alias.alias_target = Some("demo-alb-1.eu-west-1.elb.example.test. (Z0DEMOALB00001)".to_owned());
    let mut weighted = demo_record("web.corp.example.test.", "A", Some(60), &["10.0.1.10"]);
    weighted.routing = Some("Weighted: 70".to_owned());
    weighted.set_identifier = Some("blue".to_owned());
    let mut latency = demo_record("api.corp.example.test.", "A", Some(60), &["10.0.2.10"]);
    latency.routing = Some("Latency: eu-west-1".to_owned());
    latency.set_identifier = Some("ireland".to_owned());
    let mut failover = demo_record("ha.corp.example.test.", "A", Some(30), &["10.0.3.10"]);
    failover.routing = Some("Failover: PRIMARY".to_owned());
    failover.set_identifier = Some("primary".to_owned());
    let mut geo = demo_record("geo.corp.example.test.", "A", Some(300), &["10.0.4.10"]);
    geo.routing = Some("Geolocation: ES".to_owned());
    geo.set_identifier = Some("spain".to_owned());
    let mut multi = demo_record("mv.corp.example.test.", "A", Some(60), &["10.0.5.10"]);
    multi.routing = Some("Multivalue answer".to_owned());
    multi.set_identifier = Some("one".to_owned());
    let records = vec![
        demo_record(
            "corp.example.test.",
            "NS",
            Some(172_800),
            &["ns-1.example.test.", "ns-2.example.test."],
        ),
        demo_record(
            "corp.example.test.",
            "SOA",
            Some(900),
            &["ns-1.example.test. hostmaster.example.test. 1 7200 900 1209600 86400"],
        ),
        alias,
        weighted,
        latency,
        failover,
        geo,
        multi,
        demo_record(
            "db.corp.example.test.",
            "CNAME",
            Some(300),
            &["db1.example.test."],
        ),
        demo_record(
            "mail.corp.example.test.",
            "MX",
            Some(300),
            &["10 mx1.example.test."],
        ),
        demo_record("corp.example.test.", "TXT", Some(300), &["\"v=spf1 -all\""]),
    ];
    let profile = Route53Profile {
        id: "rp-0demo00000000001".to_owned(),
        name: "shared-dns".to_owned(),
        status: "COMPLETE".to_owned(),
        share_status: Some("NOT_SHARED".to_owned()),
        owner_id: Some("123456789012".to_owned()),
        vpcs: vec!["vpc-0demo0000000000a".to_owned()],
        resources: vec![
            "Private hosted zone: corp.example.test. (Z0DEMOPRIVATE01)".to_owned(),
            "Resolver rule: forward-corp (rslvr-rr-0demo000000001)".to_owned(),
            "DNS Firewall rule group: block-bad (rslvr-frg-0demo0000001)".to_owned(),
        ],
    };
    let forward = ResolverRule {
        id: "rslvr-rr-0demo000000001".to_owned(),
        name: Some("forward-corp".to_owned()),
        domain: "onprem.example.test.".to_owned(),
        rule_type: "FORWARD".to_owned(),
        targets: vec!["192.0.2.10:53".to_owned(), "192.0.2.11:53".to_owned()],
        endpoint_id: Some("rslvr-out-0demo000000001".to_owned()),
        owner_id: Some("123456789012".to_owned()),
        share_status: Some("NOT_SHARED".to_owned()),
        vpcs: vec!["vpc-0demo0000000000a".to_owned()],
    };
    let system = ResolverRule {
        id: "rslvr-autodefined-rr-internet".to_owned(),
        name: Some("Internet Resolver".to_owned()),
        domain: ".".to_owned(),
        rule_type: "RECURSIVE".to_owned(),
        owner_id: Some("Route 53 Resolver".to_owned()),
        share_status: Some("NOT_SHARED".to_owned()),
        vpcs: vec!["vpc-0demo0000000000a".to_owned()],
        ..ResolverRule::default()
    };
    let sys_rule = ResolverRule {
        id: "rslvr-autodefined-rr-demo".to_owned(),
        name: Some("Local VPC names".to_owned()),
        domain: "compute.internal".to_owned(),
        rule_type: "SYSTEM".to_owned(),
        owner_id: Some("Route 53 Resolver".to_owned()),
        share_status: Some("NOT_SHARED".to_owned()),
        ..ResolverRule::default()
    };
    let endpoints = vec![
        ResolverEndpoint {
            id: "rslvr-out-0demo000000001".to_owned(),
            name: Some("outbound-corp".to_owned()),
            direction: "OUTBOUND".to_owned(),
            status: "OPERATIONAL".to_owned(),
            vpc_id: Some("vpc-0demo0000000000a".to_owned()),
            ips: vec![
                "10.0.1.50 (subnet-0demo000000000a1)".to_owned(),
                "10.0.2.50 (subnet-0demo000000000a2)".to_owned(),
            ],
        },
        ResolverEndpoint {
            id: "rslvr-in-0demo0000000001".to_owned(),
            name: Some("inbound-corp".to_owned()),
            direction: "INBOUND".to_owned(),
            status: "OPERATIONAL".to_owned(),
            vpc_id: Some("vpc-0demo0000000000a".to_owned()),
            ips: vec!["10.0.1.60 (subnet-0demo000000000a1)".to_owned()],
        },
    ];
    DnsState {
        zones,
        records,
        profiles: vec![profile],
        rules: vec![forward, system, sys_rule],
        endpoints,
        errors: Vec::new(),
    }
}
fn demo_storage() -> StorageState {
    let mut efs = demo_fs(
        StorageService::Efs,
        "fs-0demo0000000001",
        "shared-data",
        "EFS",
    );
    efs.performance_mode = Some("generalPurpose".to_owned());
    efs.throughput_mode = Some("elastic".to_owned());
    efs.size_bytes = Some(52_428_800);
    efs.dns_name = Some("fs-0demo0000000001.efs.eu-west-1.example.test".to_owned());
    let mut win = demo_fs(
        StorageService::Fsx,
        "fs-0demo0000000002",
        "win-shares",
        "WINDOWS",
    );
    win.storage_capacity_gib = Some(1024);
    win.storage_type = Some("SSD".to_owned());
    win.throughput_capacity_mibps = Some(64);
    win.deployment_type = Some("MULTI_AZ_1".to_owned());
    win.dns_name = Some("amznfsxdemo.corp.example.test".to_owned());
    win.props = vec![
        "Active Directory: d-0demo00000".to_owned(),
        "Preferred subnet: subnet-0demo000000000a1".to_owned(),
    ];
    let mut lustre = demo_fs(
        StorageService::Fsx,
        "fs-0demo0000000003",
        "scratch",
        "LUSTRE",
    );
    lustre.storage_capacity_gib = Some(1200);
    lustre.storage_type = Some("SSD".to_owned());
    lustre.deployment_type = Some("SCRATCH_2".to_owned());
    lustre.dns_name = Some("fs-0demo0000000003.fsx.eu-west-1.example.test".to_owned());
    lustre.props = vec!["Mount name: demo".to_owned()];
    let mut ontap = demo_fs(StorageService::Fsx, "fs-0demo0000000004", "netapp", "ONTAP");
    ontap.storage_capacity_gib = Some(1024);
    ontap.storage_type = Some("SSD".to_owned());
    ontap.throughput_capacity_mibps = Some(128);
    ontap.deployment_type = Some("MULTI_AZ_1".to_owned());
    ontap.props =
        vec!["Management endpoint: management.fs-0demo0000000004.example.test".to_owned()];
    let mut zfs = demo_fs(
        StorageService::Fsx,
        "fs-0demo0000000005",
        "zfs-home",
        "OPENZFS",
    );
    zfs.storage_capacity_gib = Some(512);
    zfs.storage_type = Some("SSD".to_owned());
    zfs.throughput_capacity_mibps = Some(160);
    zfs.deployment_type = Some("SINGLE_AZ_1".to_owned());
    zfs.props = vec!["Root volume: fsvol-0demo000000001".to_owned()];
    let children = vec![
        (
            "fs-0demo0000000001".to_owned(),
            demo_child(
                "Mount target",
                "fsmt-0demo0000000001",
                "",
                &[
                    "Subnet: subnet-0demo000000000a1",
                    "Availability zone: eu-west-1a",
                    "IP address: 10.0.1.25",
                ],
            ),
        ),
        (
            "fs-0demo0000000001".to_owned(),
            demo_child(
                "Access point",
                "fsap-0demo0000000001",
                "app-uploads",
                &["Path: /uploads", "POSIX user: 1000:1000"],
            ),
        ),
        (
            "fs-0demo0000000004".to_owned(),
            demo_child(
                "Volume",
                "fsvol-0demo000000002",
                "vol1",
                &["Junction path: /vol1", "Size (MiB): 102400"],
            ),
        ),
        (
            "fs-0demo0000000004".to_owned(),
            demo_child("SVM", "svm-0demo0000000001", "svm1", &["Subtype: DEFAULT"]),
        ),
        (
            "fs-0demo0000000005".to_owned(),
            demo_child(
                "Volume",
                "fsvol-0demo000000001",
                "root",
                &["Parent volume: none", "Quota (GiB): 512"],
            ),
        ),
    ];
    StorageState {
        efs: vec![efs],
        fsx: vec![win, lustre, ontap, zfs],
        children,
        errors: Vec::new(),
    }
}

/// Token text inside the fake `StartSession` response. Tests grep for it.
pub const CANARY_START_SESSION_TOKEN: &str = "canary-start-session-token-0001";

/// Node names of the eight diagnosis scenarios of demo mode, in the order (a) to (h) of
/// requirement 7.1 of the node-diagnostics spec.
pub const DIAGNOSTIC_SCENARIO_NAMES: [&str; 8] = [
    "demo-stopped",
    "demo-ping-3d",
    "demo-no-profile",
    "demo-profile",
    "demo-agent-old",
    "demo-agent-no-remote-host",
    "demo-hybrid-lost",
    "demo-inactive",
];
/// Fake AWS backend. SSM pages are served by index; the page token is the next index.
pub struct FakeAws {
    pub identity: Identity,
    pub ssm_pages: Vec<Vec<SsmInstance>>,
    pub ec2_instances: Vec<Ec2Instance>,
    pub deny_ssm: bool,
    pub deny_ec2: bool,
    pub identity_error: Mutex<Option<AppError>>,
    identity_override: Mutex<Option<Identity>>,
    start_error: Mutex<Option<AppError>>,
    terminate_error: Mutex<Option<AppError>>,
    start_requests: Mutex<Vec<StartSessionRequest>>,
    terminated: Mutex<Vec<String>>,
    advance_on_start: Mutex<Option<GenerationGate>>,
    hold_start: AtomicBool,
    ssm_denied: AtomicBool,
    ec2_denied: AtomicBool,
    start_calls: AtomicUsize,
    terminate_calls: AtomicUsize,
    identity_calls: AtomicUsize,
    ssm_calls: AtomicUsize,
    ec2_calls: AtomicUsize,
    exec: Mutex<ExecState>,
    disks: Mutex<DiskState>,
    dbs: Mutex<DbState>,
    storage: Mutex<StorageState>,
    dns: Mutex<DnsState>,
    containers: Mutex<ContainerState>,
    inventory: Mutex<InventoryState>,
    automation: Mutex<AutomationState>,
    detail: Mutex<DetailState>,
    edge: Mutex<EdgeState>,
    metrics: Mutex<MetricsState>,
    data_stores: Mutex<DataStoreState>,
    ssm_override: Mutex<Option<Vec<Vec<SsmInstance>>>>,
    log: Mutex<Vec<&'static str>>,
}

#[derive(Default)]
struct MetricsState {
    error: Option<AppError>,
    empty: bool,
    calls: Vec<(String, usize, u32)>,
}
impl FakeAws {
    pub fn new(identity: Identity) -> Self {
        Self {
            identity,
            ssm_pages: Vec::new(),
            ec2_instances: Vec::new(),
            deny_ssm: false,
            deny_ec2: false,
            identity_error: Mutex::new(None),
            identity_override: Mutex::new(None),
            start_error: Mutex::new(None),
            terminate_error: Mutex::new(None),
            start_requests: Mutex::new(Vec::new()),
            terminated: Mutex::new(Vec::new()),
            advance_on_start: Mutex::new(None),
            hold_start: AtomicBool::new(false),
            ssm_denied: AtomicBool::new(false),
            ec2_denied: AtomicBool::new(false),
            start_calls: AtomicUsize::new(0),
            terminate_calls: AtomicUsize::new(0),
            identity_calls: AtomicUsize::new(0),
            ssm_calls: AtomicUsize::new(0),
            ec2_calls: AtomicUsize::new(0),
            exec: Mutex::new(ExecState {
                documents: BTreeMap::from([
                    (
                        "AWS-RunShellScript".to_owned(),
                        doc("AWS-RunShellScript", "Linux"),
                    ),
                    (
                        "AWS-RunPowerShellScript".to_owned(),
                        doc("AWS-RunPowerShellScript", "Windows"),
                    ),
                    (
                        "AWS-RunPatchBaseline".to_owned(),
                        DocumentInfo {
                            platform_types: ["Windows", "Linux", "MacOS"]
                                .map(str::to_owned)
                                .to_vec(),
                            parameter_names: [
                                "Operation",
                                "RebootOption",
                                "InstallOverrideList",
                                "BaselineOverride",
                                "SnapshotId",
                            ]
                            .map(str::to_owned)
                            .to_vec(),
                            ..doc("AWS-RunPatchBaseline", "Linux")
                        },
                    ),
                ]),
                status: ("Pending".to_owned(), "Pending".to_owned()),
                ..ExecState::default()
            }),
            disks: Mutex::new(DiskState::default()),
            dbs: Mutex::new(DbState::default()),
            storage: Mutex::new(StorageState::default()),
            dns: Mutex::new(DnsState::default()),
            containers: Mutex::new(ContainerState::default()),
            inventory: Mutex::new(InventoryState::default()),
            automation: Mutex::new(AutomationState::default()),
            detail: Mutex::new(DetailState::default()),
            edge: Mutex::new(EdgeState::default()),
            metrics: Mutex::new(MetricsState::default()),
            data_stores: Mutex::new(DataStoreState::default()),
            log: Mutex::new(Vec::new()),
            ssm_override: Mutex::new(None),
        }
    }

    /// Synthetic fleet for demo mode and tests: `n` nodes in pages of 50. Every tenth node is a
    /// hybrid `mi-` node without an EC2 record, one in seven is not Online, and every node past
    /// the 762 addresses of the three documentation ranges has no IP. Account `123456789012`.
    /// Addresses come only from 192.0.2.0/24, 198.51.100.0/24 and 203.0.113.0/24 (RFC 5737).
    pub fn demo_fleet(n: usize) -> Self {
        const BLOCKS: [&str; 3] = ["192.0.2", "198.51.100", "203.0.113"];
        let mut aws = Self::new(Identity {
            account_id: "123456789012".to_owned(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Demo/demo-user".to_owned(),
        });
        let mut ssm = Vec::with_capacity(n);
        let mut ec2 = Vec::new();
        for i in 0..n {
            let hybrid = i % 10 == 9;
            let id = format!("{}-0123456789{i:07x}", if hybrid { "mi" } else { "i" });
            let ip = (i < BLOCKS.len() * 254)
                .then(|| format!("{}.{}", BLOCKS[i % BLOCKS.len()], i / BLOCKS.len() + 1));
            let ping = match i % 7 {
                3 => PingStatus::ConnectionLost,
                5 => PingStatus::Inactive,
                _ => PingStatus::Online,
            };
            ssm.push(SsmInstance {
                id: id.clone(),
                ping,
                agent_version: Some("3.3.808.0".to_owned()),
                platform: Some("Linux".to_owned()),
                computer_name: Some(format!("demo-node-{i}")),
                ip_address: ip.clone(),
                ..Default::default()
            });
            if !hybrid {
                let tags = BTreeMap::from([
                    ("Name".to_owned(), format!("demo-node-{i}")),
                    (
                        "Env".to_owned(),
                        if i % 2 == 0 { "dev" } else { "stage" }.to_owned(),
                    ),
                ]);
                ec2.push(Ec2Instance {
                    id,
                    state: "running".to_owned(),
                    private_ip: ip,
                    tags,
                    ..Default::default()
                });
            }
        }
        aws.ssm_pages = ssm.chunks(50).map(<[SsmInstance]>::to_vec).collect();
        aws.ec2_instances = ec2;
        lock(&aws.disks).demo_volumes = true;
        *lock(&aws.storage) = demo_storage();
        *lock(&aws.dns) = demo_dns();
        *lock(&aws.containers) = demo_containers();
        *lock(&aws.inventory) = demo_inventory();
        *lock(&aws.automation) = demo_automation();
        lock(&aws.detail).demo_any = true;
        lock(&aws.edge).enabled = true;
        lock(&aws.data_stores).enabled = true;
        {
            let (instances, clusters) = demo_databases();
            let mut g = lock(&aws.dbs);
            g.instances = instances;
            g.clusters = clusters;
        }
        {
            let mut g = lock(&aws.exec);
            g.demo_script = true;
            g.stdout = "nginx.service: active (running)\n".to_owned();
        }
        {
            let ids: Vec<String> = aws
                .ssm_pages
                .first()
                .map(|p| p.iter().take(3).map(|s| s.id.clone()).collect())
                .unwrap_or_default();
            lock(&aws.exec).history = demo_history(&ids);
        }
        aws
    }
    /// Demo mode only (B3): replace the last eight nodes of the fleet with the eight diagnosis
    /// scenarios, so the node counts of `demo_fleet(n)` do not change (1,000 rows, 20 SSM pages).
    /// Six scenarios are managed nodes and two are running EC2 instances Systems Manager does not
    /// list. Names: see `DIAGNOSTIC_SCENARIO_NAMES`. Ping ages are relative to the wall clock
    /// because the demo fleet is loaded with the system clock. Addresses are RFC 5737 only.
    pub fn add_diagnostic_scenarios(&mut self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        let mut flat: Vec<SsmInstance> = self.ssm_pages.drain(..).flatten().collect();
        let removed: Vec<String> = flat
            .split_off(flat.len().saturating_sub(DIAGNOSTIC_SCENARIO_NAMES.len()))
            .into_iter()
            .map(|s| s.id)
            .collect();
        self.ec2_instances.retain(|e| !removed.contains(&e.id));
        let id =
            |hybrid: bool, n: u32| format!("{}-0d1a9{n:012x}", if hybrid { "mi" } else { "i" });
        let ssm =
            |n: u32, name: &str, ping: PingStatus, agent: &str, last: Option<i64>, ip: &str| {
                SsmInstance {
                    id: id(false, n),
                    ping,
                    agent_version: Some(agent.to_owned()),
                    platform: Some("Linux".to_owned()),
                    computer_name: Some(name.to_owned()),
                    ip_address: Some(ip.to_owned()),
                    last_ping: last,
                    platform_type: Some("Linux".to_owned()),
                }
            };
        let ec2 = |n: u32, name: &str, state: &str, ip: &str| Ec2Instance {
            id: id(false, n),
            state: state.to_owned(),
            private_ip: Some(ip.to_owned()),
            tags: BTreeMap::from([("Name".to_owned(), name.to_owned())]),
            ..Default::default()
        };
        let names = DIAGNOSTIC_SCENARIO_NAMES;
        let lost = PingStatus::ConnectionLost;
        let inactive = PingStatus::Inactive;
        // (a) stopped instance that Systems Manager still lists as ConnectionLost.
        flat.push(ssm(
            1,
            names[0],
            lost,
            "3.3.808.0",
            Some(now - 7_200),
            "192.0.2.201",
        ));
        let mut a = ec2(1, names[0], "stopped", "192.0.2.201");
        a.state_reason = Some("User initiated".to_owned());
        a.instance_profile = Some("demo-profile".to_owned());
        a.launch_time = Some(now - 30 * 86_400);
        self.ec2_instances.push(a);
        // (b) running, ConnectionLost, last ping three days before the load.
        flat.push(ssm(
            2,
            names[1],
            lost,
            "3.3.808.0",
            Some(now - 3 * 86_400),
            "192.0.2.202",
        ));
        self.ec2_instances
            .push(ec2(2, names[1], "running", "192.0.2.202"));
        // (c) running, not listed by Systems Manager, no instance profile.
        self.ec2_instances
            .push(ec2(3, names[2], "running", "192.0.2.203"));
        // (d) running, not listed, an instance profile attached.
        let mut d = ec2(4, names[3], "running", "192.0.2.204");
        d.instance_profile = Some("demo-profile".to_owned());
        self.ec2_instances.push(d);
        // (e) agent below both tunnel minimums, (f) below the remote-host minimum only.
        flat.push(ssm(5, names[4], inactive, "2.9.0.0", None, "192.0.2.205"));
        self.ec2_instances
            .push(ec2(5, names[4], "running", "192.0.2.205"));
        flat.push(ssm(6, names[5], inactive, "3.0.300.0", None, "192.0.2.206"));
        self.ec2_instances
            .push(ec2(6, names[5], "running", "192.0.2.206"));
        // (g) hybrid node, ConnectionLost.
        flat.push(SsmInstance {
            id: id(true, 7),
            ping: lost,
            agent_version: Some("3.3.808.0".to_owned()),
            platform: Some("Linux".to_owned()),
            computer_name: Some(names[6].to_owned()),
            ip_address: Some("192.0.2.207".to_owned()),
            last_ping: Some(now - 5_400),
            platform_type: Some("Linux".to_owned()),
        });
        // (h) Inactive, no last ping time.
        flat.push(ssm(8, names[7], inactive, "3.3.808.0", None, "192.0.2.208"));
        self.ec2_instances
            .push(ec2(8, names[7], "running", "192.0.2.208"));
        self.ssm_pages = flat.chunks(50).map(<[SsmInstance]>::to_vec).collect();
    }
    /// Make DescribeInstanceInformation return AccessDenied from now on (or stop doing so).
    pub fn set_ssm_denied(&self, denied: bool) {
        self.ssm_denied.store(denied, Ordering::SeqCst);
    }
    /// Same for DescribeInstances.
    pub fn set_ec2_denied(&self, denied: bool) {
        self.ec2_denied.store(denied, Ordering::SeqCst);
    }
    /// Replace the managed-node pages from now on (a node changes state between two reads).
    pub fn set_ssm_pages(&self, pages: Vec<Vec<SsmInstance>>) {
        *lock(&self.ssm_override) = Some(pages);
    }

    /// Script the file systems and detail children the fake returns.
    /// Script the hosted zones and the records every zone returns.
    pub fn set_dns(&self, zones: Vec<HostedZone>, records: Vec<DnsRecord>) {
        let mut g = lock(&self.dns);
        g.zones = zones;
        g.records = records;
    }

    /// Script the regional Route 53 lists.
    pub fn set_dns_regional(
        &self,
        profiles: Vec<Route53Profile>,
        rules: Vec<ResolverRule>,
        endpoints: Vec<ResolverEndpoint>,
    ) {
        let mut g = lock(&self.dns);
        g.profiles = profiles;
        g.rules = rules;
        g.endpoints = endpoints;
    }

    /// Script the ECS clusters, `(cluster, service)` pairs and `(service, task)` pairs.
    pub fn set_ecs(
        &self,
        clusters: Vec<EcsCluster>,
        services: Vec<(String, EcsService)>,
        tasks: Vec<(String, EcsTask)>,
    ) {
        let mut g = lock(&self.containers);
        g.clusters = clusters;
        g.services = services;
        g.tasks = tasks;
    }

    /// Script the EKS clusters and what every cluster returns for its three lists.
    pub fn set_eks(
        &self,
        clusters: Vec<EksCluster>,
        nodegroups: Vec<EksNodegroup>,
        fargate: Vec<EksFargateProfile>,
        addons: Vec<EksAddon>,
    ) {
        let mut g = lock(&self.containers);
        g.eks_clusters = clusters;
        g.nodegroups = nodegroups;
        g.fargate = fargate;
        g.addons = addons;
    }

    /// Make the ECS or EKS call of one IAM action fail; `None` clears it.
    pub fn set_container_error(&self, action: &str, err: Option<AppError>) {
        let mut g = lock(&self.containers);
        g.errors.retain(|(a, _)| a != action);
        if let Some(e) = err {
            g.errors.push((action.to_owned(), e));
        }
    }
    /// Make the Config call of one IAM action fail (`config:SelectAggregateResourceConfig`, ...).
    pub fn set_inventory_error(&self, action: &str, err: Option<AppError>) {
        let mut g = lock(&self.inventory);
        g.errors.retain(|(a, _)| a != action);
        if let Some(e) = err {
            g.errors.push((action.to_owned(), e));
        }
    }
    /// Script the aggregators and resources of the Config fake.
    pub fn set_inventory(&self, aggregators: Vec<Aggregator>, resources: Vec<FakeResource>) {
        let mut g = lock(&self.inventory);
        g.aggregators = aggregators;
        g.resources = resources;
    }
    /// Advanced queries the fake received, in order.
    pub fn inventory_queries(&self) -> Vec<String> {
        lock(&self.inventory).queries.clone()
    }
    /// Make the Route 53 call of one IAM action fail; `None` clears it.
    pub fn set_dns_error(&self, action: &str, err: Option<AppError>) {
        let mut g = lock(&self.dns);
        g.errors.retain(|(a, _)| a != action);
        if let Some(e) = err {
            g.errors.push((action.to_owned(), e));
        }
    }
    /// Script the file systems and detail children the fake returns.
    pub fn set_storage(
        &self,
        efs: Vec<StorageFs>,
        fsx: Vec<StorageFs>,
        children: Vec<(String, StorageChild)>,
    ) {
        let mut g = lock(&self.storage);
        g.efs = efs;
        g.fsx = fsx;
        g.children = children;
    }
    /// Make the storage call of one IAM action fail; `None` clears it.
    pub fn set_storage_error(&self, action: &str, err: Option<AppError>) {
        let mut g = lock(&self.storage);
        g.errors.retain(|(a, _)| a != action);
        if let Some(e) = err {
            g.errors.push((action.to_owned(), e));
        }
    }
    /// Script the DB instances and clusters the fake returns.
    pub fn set_databases(&self, instances: Vec<DbInstance>, clusters: Vec<DbCluster>) {
        let mut g = lock(&self.dbs);
        g.instances = instances;
        g.clusters = clusters;
    }
    /// Make `describe_db_instances` and `describe_db_clusters` fail; `None` clears it.
    pub fn set_database_errors(&self, instances: Option<AppError>, clusters: Option<AppError>) {
        let mut g = lock(&self.dbs);
        g.instances_error = instances;
        g.clusters_error = clusters;
    }
    /// Script the volumes of one instance.
    pub fn set_volumes(&self, instance_id: &str, volumes: Vec<Volume>) {
        lock(&self.disks)
            .volumes
            .insert(instance_id.to_owned(), volumes);
    }
    /// Dashboards saved by `put_dashboard`, name to body.
    pub fn dashboards(&self) -> BTreeMap<String, String> {
        lock(&self.disks).dashboards.clone()
    }
    /// Make `describe_volumes`, `put_dashboard` or `delete_dashboard` fail; `None` clears it.
    pub fn set_disk_error(&self, op: &'static str, err: Option<AppError>) {
        let mut g = lock(&self.disks);
        match err {
            Some(e) => g.errors.insert(op, e),
            None => g.errors.remove(op),
        };
    }
    /// Calls to a disk operation by name.
    pub fn disk_calls(&self, op: &str) -> usize {
        lock(&self.disks).calls.get(op).copied().unwrap_or(0)
    }
    fn disk_enter(&self, op: &'static str) -> Result<(), AppError> {
        self.note(op);
        let mut g = lock(&self.disks);
        *g.calls.entry(op).or_default() += 1;
        g.errors.get(op).cloned().map_or(Ok(()), Err)
    }
    /// Detail data for one instance ID, the demo way (tests that do not use the demo fleet).
    pub fn use_demo_instance_detail(&self) {
        lock(&self.detail)
            .known
            .insert("i-0123456789abcdef0".to_owned());
    }
    /// Calls to an instance-detail operation by name.
    pub fn detail_calls(&self, op: &str) -> usize {
        lock(&self.detail).calls.get(op).copied().unwrap_or(0)
    }
    /// Make an instance-detail or Compute Optimizer operation fail; `None` clears it.
    pub fn set_detail_error(&self, op: &'static str, err: Option<AppError>) {
        let mut g = lock(&self.detail);
        match err {
            Some(e) => g.errors.insert(op, e),
            None => g.errors.remove(op),
        };
    }
    /// Every AMI lookup returns this image (`None`: a deregistered image).
    pub fn set_detail_image(&self, image: Option<AmiInfo>) {
        lock(&self.detail).image_override = Some(image);
    }
    /// Every instance recommendation call returns this (`None`: no recommendation).
    pub fn set_detail_recommendation(&self, rec: Option<InstanceRecommendation>) {
        lock(&self.detail).rec_override = Some(rec);
    }
    fn detail_enter(&self, op: &'static str) -> Result<(), AppError> {
        self.note(op);
        let mut g = lock(&self.detail);
        *g.calls.entry(op).or_default() += 1;
        g.errors.get(op).cloned().map_or(Ok(()), Err)
    }
    /// CloudFront and ACM demo data, for tests that do not use the demo fleet.
    /// Make `GetMetricData` fail with `err` (or work again).
    pub fn set_metrics_error(&self, err: Option<AppError>) {
        lock(&self.metrics).error = err;
    }
    /// Make `GetMetricData` answer without any data point.
    pub fn set_metrics_empty(&self, empty: bool) {
        lock(&self.metrics).empty = empty;
    }
    /// `(region, query count, period)` of every `GetMetricData` call.
    pub fn metric_calls(&self) -> Vec<(String, usize, u32)> {
        lock(&self.metrics).calls.clone()
    }
    /// Demo DynamoDB tables and S3 buckets.
    pub fn use_demo_data_stores(&self) {
        lock(&self.data_stores).enabled = true;
    }
    /// Make a DynamoDB or S3 operation fail (by port method name), or work again.
    pub fn set_data_store_error(&self, op: &'static str, err: Option<AppError>) {
        let mut g = lock(&self.data_stores);
        match err {
            Some(e) => g.errors.insert(op, e),
            None => g.errors.remove(op),
        };
    }
    pub fn use_demo_edge(&self) {
        lock(&self.edge).enabled = true;
    }
    pub fn edge_calls(&self, op: &str) -> usize {
        lock(&self.edge).calls.get(op).copied().unwrap_or(0)
    }
    pub fn set_edge_error(&self, op: &'static str, err: Option<AppError>) {
        let mut g = lock(&self.edge);
        match err {
            Some(e) => g.errors.insert(op, e),
            None => g.errors.remove(op),
        };
    }
    fn edge_enter(&self, op: &'static str) -> Result<bool, AppError> {
        self.note(op);
        let mut g = lock(&self.edge);
        *g.calls.entry(op).or_default() += 1;
        g.errors.get(op).cloned().map_or(Ok(g.enabled), Err)
    }
    /// Calls to the Run Command operations.
    pub fn exec_calls(&self) -> ExecCallCounts {
        lock(&self.exec).counts
    }

    /// Every call, in order, by operation name (`identity`, `describe_document`, `send_command`, ...).
    pub fn call_log(&self) -> Vec<&'static str> {
        lock(&self.log).clone()
    }

    pub fn set_document(&self, info: DocumentInfo) {
        lock(&self.exec).documents.insert(info.name.clone(), info);
    }

    /// Make one Run Command operation fail with `err`; `None` clears it.
    pub fn set_exec_error(&self, op: ExecOp, err: Option<AppError>) {
        let mut g = lock(&self.exec);
        match err {
            Some(e) => g.errors.insert(op as u8, e),
            None => g.errors.remove(&(op as u8)),
        };
    }

    /// Status and details of every command and every node without its own override.
    pub fn set_command_status(&self, status: &str, details: &str) {
        lock(&self.exec).status = (status.to_owned(), details.to_owned());
    }

    pub fn set_node_status(&self, instance_id: &str, status: &str, details: &str) {
        lock(&self.exec).node_status.insert(
            instance_id.to_owned(),
            (status.to_owned(), details.to_owned()),
        );
    }

    /// Past commands, served by `list_commands` (history) with their per-node output.
    pub fn set_history(&self, runs: Vec<HistoryRun>) {
        lock(&self.exec).history = runs;
    }
    pub fn set_find_pages(&self, pages: Vec<Vec<CommandInfo>>) {
        lock(&self.exec).find_pages = pages;
    }

    pub fn set_endless_pages(&self, endless: bool) {
        lock(&self.exec).endless = endless;
    }

    pub fn set_endless_invocations(&self, endless: bool) {
        lock(&self.exec).endless_invocations = endless;
    }

    pub fn set_output(&self, stdout: &str, stderr: &str) {
        let mut g = lock(&self.exec);
        g.stdout = stdout.to_owned();
        g.stderr = stderr.to_owned();
    }

    /// Advance this gate while the next `send_command` is in flight.
    pub fn advance_generation_on_send(&self, gate: GenerationGate) {
        lock(&self.exec).advance_on_send = Some(gate);
    }

    pub fn send_requests(&self) -> Vec<SendCommandRequest> {
        lock(&self.exec).send_requests.clone()
    }

    pub fn cancel_requests(&self) -> Vec<(String, Option<Vec<String>>)> {
        lock(&self.exec).cancel_requests.clone()
    }

    fn note(&self, op: &'static str) {
        lock(&self.log).push(op);
    }

    fn exec_error(&self, op: ExecOp) -> Option<AppError> {
        lock(&self.exec).errors.get(&(op as u8)).cloned()
    }

    pub fn calls(&self) -> CallCounts {
        CallCounts {
            identity: self.identity_calls.load(Ordering::SeqCst),
            ssm: self.ssm_calls.load(Ordering::SeqCst),
            ec2: self.ec2_calls.load(Ordering::SeqCst),
            start_session: self.start_calls.load(Ordering::SeqCst),
            terminate_session: self.terminate_calls.load(Ordering::SeqCst),
        }
    }
    /// Make `start_session` fail with `err`; `None` clears it.
    pub fn set_start_error(&self, err: Option<AppError>) {
        *lock(&self.start_error) = err;
    }
    /// Make `terminate_session` fail with `err`; `None` clears it.
    pub fn set_terminate_error(&self, err: Option<AppError>) {
        *lock(&self.terminate_error) = err;
    }
    /// Advance this generation gate during the next `start_session` (a context change in flight).
    pub fn advance_generation_on_start(&self, gate: GenerationGate) {
        *lock(&self.advance_on_start) = Some(gate);
    }
    /// Keep the next start_session call pending until release_start is called.
    pub fn hold_start(&self) {
        self.hold_start.store(true, Ordering::SeqCst);
    }
    pub fn release_start(&self) {
        self.hold_start.store(false, Ordering::SeqCst);
    }
    pub fn start_requests(&self) -> Vec<StartSessionRequest> {
        lock(&self.start_requests).clone()
    }
    /// Session IDs passed to `terminate_session`, in call order.
    pub fn terminated_sessions(&self) -> Vec<String> {
        lock(&self.terminated).clone()
    }

    /// Make the next `caller_identity` return `Some(err)`; `None` clears it.
    pub fn set_identity_error(&self, err: Option<AppError>) {
        *lock(&self.identity_error) = err;
    }

    /// Change the identity returned from now on (account change after refresh).
    pub fn set_identity(&self, identity: Identity) {
        *lock(&self.identity_override) = Some(identity);
    }
    /// Demo Automation documents and executions, for tests that do not use the demo fleet.
    pub fn use_demo_automation(&self) {
        *lock(&self.automation) = demo_automation();
    }
    /// Fail every call of this IAM action (for example `ssm:GetDocument`), or stop failing.
    pub fn set_automation_error(&self, action: &str, err: Option<AppError>) {
        let mut g = lock(&self.automation);
        g.errors.retain(|(a, _)| a != action);
        if let Some(e) = err {
            g.errors.push((action.to_owned(), e));
        }
    }
    /// Make the next start fail with `err`. When `took_effect` is true the execution exists anyway.
    pub fn push_start_automation_failure(&self, err: AppError, took_effect: bool) {
        lock(&self.automation)
            .start_failures
            .push((err, took_effect));
    }
    pub fn automation_starts(&self) -> Vec<StartAutomationRequest> {
        lock(&self.automation).started.clone()
    }
    pub fn automation_stops(&self) -> Vec<String> {
        lock(&self.automation).stopped.clone()
    }
    pub fn set_automation_page_size(&self, n: usize) {
        lock(&self.automation).page_size = n.max(1);
    }
    /// Every Nth `ListDocuments` call answers `Throttled`. 0 stops it.
    pub fn set_document_throttle(&self, every: usize) {
        lock(&self.automation).throttle_every = every;
    }
    /// Replace the Run Command documents with `n` generated ones (owner Amazon).
    pub fn use_many_command_docs(&self, n: usize) {
        let mut g = lock(&self.automation);
        let template = g.command_docs.first().cloned();
        g.command_docs = (0..n)
            .map(|i| {
                let mut d = template
                    .clone()
                    .unwrap_or(super::automation::FakeCommandDoc {
                        name: String::new(),
                        owner: "Amazon".to_owned(),
                        platforms: vec!["Linux".to_owned()],
                        description: String::new(),
                        content: serde_json::json!({}),
                    });
                d.name = format!("AWS-Generated{i:05}");
                d.owner = "Amazon".to_owned();
                d
            })
            .collect();
    }
    /// `(ListDocuments calls, DescribeDocument calls)` of the documents fake.
    pub fn document_calls(&self) -> (usize, usize) {
        let g = lock(&self.automation);
        (g.list_calls.get(), g.describe_calls.get())
    }
    pub fn add_automation_document(&self, doc: super::automation::FakeDoc) {
        lock(&self.automation).docs.push(doc);
    }
    pub fn set_identity_account(&mut self, account_id: &str) {
        self.identity.account_id = account_id.to_owned();
    }
}

impl AwsApi for FakeAws {
    async fn caller_identity(&self, _scope: &Scope<'_>) -> Result<Identity, AppError> {
        self.note("identity");
        self.identity_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(e) = lock(&self.identity_error).clone() {
            return Err(e);
        }
        Ok(lock(&self.identity_override)
            .clone()
            .unwrap_or_else(|| self.identity.clone()))
    }

    async fn describe_instance_information(
        &self,
        _scope: &Scope<'_>,
        page_token: Option<&str>,
    ) -> Result<SsmPage, AppError> {
        self.note("ssm");
        self.ssm_calls.fetch_add(1, Ordering::SeqCst);
        if self.deny_ssm || self.ssm_denied.load(Ordering::SeqCst) {
            return Err(AppError::access_denied(
                "ssm:DescribeInstanceInformation",
                "not authorized",
            ));
        }
        let idx: usize = match page_token {
            None => 0,
            Some(t) => t
                .parse()
                .map_err(|_| AppError::validation("bad page token"))?,
        };
        let pages = lock(&self.ssm_override)
            .clone()
            .unwrap_or_else(|| self.ssm_pages.clone());
        let items = pages.get(idx).cloned().unwrap_or_default();
        let next_token = (idx + 1 < pages.len()).then(|| (idx + 1).to_string());
        Ok(SsmPage { items, next_token })
    }

    async fn describe_instances(
        &self,
        _scope: &Scope<'_>,
        instance_ids: &[String],
    ) -> Result<Vec<Ec2Instance>, AppError> {
        self.note("ec2");
        self.ec2_calls.fetch_add(1, Ordering::SeqCst);
        if self.deny_ec2 || self.ec2_denied.load(Ordering::SeqCst) {
            return Err(AppError::access_denied(
                "ec2:DescribeInstances",
                "not authorized",
            ));
        }
        Ok(self
            .ec2_instances
            .iter()
            .filter(|e| instance_ids.is_empty() || instance_ids.contains(&e.id))
            .cloned()
            .collect())
    }
    async fn start_session(
        &self,
        _scope: &Scope<'_>,
        request: &StartSessionRequest,
    ) -> Result<StartedSession, AppError> {
        self.note("start_session");
        let n = self.start_calls.fetch_add(1, Ordering::SeqCst) + 1;
        lock(&self.start_requests).push(request.clone());
        while self.hold_start.load(Ordering::SeqCst) {
            YieldOnce(false).await;
        }
        if let Some(gate) = lock(&self.advance_on_start).take() {
            gate.advance();
        }
        if let Some(e) = lock(&self.start_error).clone() {
            return Err(e);
        }
        let session_id = format!("alice-{n:04}");
        let response = format!(
            r#"{{"SessionId":"{session_id}","StreamUrl":"wss://fake.invalid/{n}","TokenValue":"{CANARY_START_SESSION_TOKEN}"}}"#
        );
        Ok(StartedSession {
            session_id,
            response: Secret::new(response),
        })
    }
    async fn terminate_session(
        &self,
        _scope: &Scope<'_>,
        session_id: &str,
    ) -> Result<(), AppError> {
        self.note("terminate_session");
        self.terminate_calls.fetch_add(1, Ordering::SeqCst);
        lock(&self.terminated).push(session_id.to_owned());
        match lock(&self.terminate_error).clone() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
    async fn describe_document(
        &self,
        _scope: &Scope<'_>,
        name: &str,
    ) -> Result<DocumentInfo, AppError> {
        self.note("describe_document");
        lock(&self.exec).counts.describe_document += 1;
        if let Some(e) = self.exec_error(ExecOp::DescribeDocument) {
            return Err(e);
        }
        lock(&self.exec)
            .documents
            .get(name)
            .cloned()
            .ok_or_else(|| AppError::unsupported("The document is not available"))
    }

    async fn send_command(
        &self,
        _scope: &Scope<'_>,
        request: &SendCommandRequest,
    ) -> Result<CommandInfo, AppError> {
        self.note("send_command");
        let gate = {
            let mut g = lock(&self.exec);
            g.counts.send_command += 1;
            g.send_requests.push(request.clone());
            g.advance_on_send.take()
        };
        // Let a concurrent caller run before this call answers (double-press test).
        YieldOnce(false).await;
        if let Some(gate) = gate {
            gate.advance();
        }
        if let Some(e) = self.exec_error(ExecOp::SendCommand) {
            return Err(e);
        }
        let mut g = lock(&self.exec);
        let n = g.send_requests.len();
        let info = CommandInfo {
            command_id: format!("00000000-0000-4000-8000-{n:012}"),
            status: "Pending".to_owned(),
            status_details: "Pending".to_owned(),
            comment: request.comment.clone(),
            document_name: request.document_name.clone(),
            requested_at: None,
            parameters: request.parameters.clone(),
            ..CommandInfo::default()
        };
        g.commands.push(CommandInfo {
            target_count: u32::try_from(request.instance_ids.len()).unwrap_or(u32::MAX),
            ..info.clone()
        });
        g.cmd_instances
            .insert(info.command_id.clone(), request.instance_ids.clone());
        if g.demo_script {
            let text = request
                .parameters
                .get("commands")
                .map_or(String::new(), |l| l.join("\n"));
            g.cmd_text.insert(info.command_id.clone(), text);
        }
        Ok(info)
    }

    async fn list_commands(
        &self,
        _scope: &Scope<'_>,
        request: &ListCommandsRequest,
    ) -> Result<CommandsPage, AppError> {
        self.note("list_commands");
        lock(&self.exec).counts.list_commands += 1;
        if let Some(e) = self.exec_error(ExecOp::ListCommands) {
            return Err(e);
        }
        let mut g = lock(&self.exec);
        if let Some(id) = &request.command_id {
            if g.demo_script {
                *g.polls.entry(id.clone()).or_insert(0) += 1;
            }
            if let Some(h) = g.history_run(id) {
                return Ok(CommandsPage {
                    items: vec![h.info.clone()],
                    next_token: None,
                });
            }
            let Some(c) = g.commands.iter().find(|c| &c.command_id == id) else {
                return Err(AppError::new(
                    ErrorKind::Validation,
                    "Unknown command ID",
                    "InvalidCommandId",
                    true,
                ));
            };
            let (status, details) = g.scripted(id).unwrap_or_else(|| g.status.clone());
            return Ok(CommandsPage {
                items: vec![CommandInfo {
                    status,
                    status_details: details,
                    ..c.clone()
                }],
                next_token: None,
            });
        }
        let idx: usize = request
            .next_token
            .as_deref()
            .map_or(Ok(0), str::parse)
            .map_err(|_| AppError::validation("bad page token"))?;
        if !g.find_pages.is_empty() {
            let items = g.find_pages.get(idx).cloned().unwrap_or_default();
            let next_token = (idx + 1 < g.find_pages.len()).then(|| (idx + 1).to_string());
            return Ok(CommandsPage { items, next_token });
        }
        if g.endless {
            return Ok(CommandsPage {
                items: Vec::new(),
                next_token: Some((idx + 1).to_string()),
            });
        }
        if !g.history.is_empty() {
            // Newest first, like AWS. Commands sent in this session have no timestamp: newest.
            let mut all: Vec<CommandInfo> = g
                .commands
                .iter()
                .cloned()
                .chain(g.history.iter().map(|h| h.info.clone()))
                .filter(|c| {
                    request
                        .document_name
                        .as_ref()
                        .is_none_or(|d| &c.document_name == d)
                        && request.status.as_ref().is_none_or(|s| &c.status == s)
                        && request
                            .invoked_after
                            .is_none_or(|t| c.requested_at.is_none_or(|r| r >= t))
                        && request
                            .invoked_before
                            .is_none_or(|t| c.requested_at.is_none_or(|r| r <= t))
                })
                .collect();
            all.sort_by(|a, b| {
                b.requested_at
                    .unwrap_or(time::OffsetDateTime::UNIX_EPOCH + time::Duration::days(100_000))
                    .cmp(&a.requested_at.unwrap_or(
                        time::OffsetDateTime::UNIX_EPOCH + time::Duration::days(100_000),
                    ))
            });
            let page = 50;
            let end = (idx + page).min(all.len());
            return Ok(CommandsPage {
                items: all[idx.min(end)..end].to_vec(),
                next_token: (end < all.len()).then(|| end.to_string()),
            });
        }
        Ok(CommandsPage {
            items: g.commands.clone(),
            next_token: None,
        })
    }

    async fn list_command_invocations(
        &self,
        _scope: &Scope<'_>,
        command_id: &str,
        page_token: Option<&str>,
    ) -> Result<InvocationsPage, AppError> {
        self.note("list_command_invocations");
        lock(&self.exec).counts.list_command_invocations += 1;
        if let Some(e) = self.exec_error(ExecOp::ListInvocations) {
            return Err(e);
        }
        let g = lock(&self.exec);
        let idx: usize = page_token.map_or(Ok(0), str::parse).unwrap_or(0);
        if let Some(h) = g.history_run(command_id) {
            return Ok(InvocationsPage {
                items: h
                    .nodes
                    .iter()
                    .map(|(id, status, details, _, _)| InvocationInfo {
                        instance_id: id.clone(),
                        status: status.clone(),
                        status_details: details.clone(),
                    })
                    .collect(),
                next_token: None,
            });
        }
        let items = if idx == 0 {
            g.cmd_instances
                .get(command_id)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|id| {
                    let (status, details) = g
                        .node_status
                        .get(&id)
                        .cloned()
                        .or_else(|| g.scripted(command_id))
                        .unwrap_or_else(|| g.status.clone());
                    InvocationInfo {
                        instance_id: id,
                        status,
                        status_details: details,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let next_token = g.endless_invocations.then(|| (idx + 1).to_string());
        Ok(InvocationsPage { items, next_token })
    }

    async fn get_command_invocation(
        &self,
        _scope: &Scope<'_>,
        command_id: &str,
        instance_id: &str,
    ) -> Result<InvocationOutput, AppError> {
        self.note("get_command_invocation");
        lock(&self.exec).counts.get_command_invocation += 1;
        if let Some(e) = self.exec_error(ExecOp::GetInvocation) {
            return Err(e);
        }
        let g = lock(&self.exec);
        if let Some(h) = g.history_run(command_id) {
            let (_, status, details, stdout, stderr) =
                h.nodes.iter().find(|n| n.0 == instance_id).ok_or_else(|| {
                    AppError::new(
                        ErrorKind::NotFound,
                        "InvocationDoesNotExist",
                        "InvocationDoesNotExist",
                        true,
                    )
                })?;
            return Ok(InvocationOutput {
                status: status.clone(),
                status_details: details.clone(),
                stdout: stdout.clone(),
                stderr: stderr.clone(),
                response_code: Some(i32::from(status != "Success")),
            });
        }
        let (status, details) = g
            .node_status
            .get(instance_id)
            .cloned()
            .or_else(|| g.scripted(command_id))
            .unwrap_or_else(|| g.status.clone());
        let stdout = g
            .demo_connectivity_output(command_id, instance_id)
            .unwrap_or_else(|| g.stdout.clone());
        Ok(InvocationOutput {
            status,
            status_details: details,
            stdout,
            stderr: g.stderr.clone(),
            response_code: Some(0),
        })
    }

    async fn cancel_command(
        &self,
        _scope: &Scope<'_>,
        command_id: &str,
        instance_ids: Option<&[String]>,
    ) -> Result<(), AppError> {
        self.note("cancel_command");
        {
            let mut g = lock(&self.exec);
            g.counts.cancel_command += 1;
            g.cancelled.insert(command_id.to_owned());
            g.cancel_requests
                .push((command_id.to_owned(), instance_ids.map(<[String]>::to_vec)));
        }
        match self.exec_error(ExecOp::CancelCommand) {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
    async fn describe_db_instances(&self, _scope: &Scope<'_>) -> Result<Vec<DbInstance>, AppError> {
        self.note("describe_db_instances");
        let g = lock(&self.dbs);
        g.instances_error
            .clone()
            .map_or_else(|| Ok(g.instances.clone()), Err)
    }
    async fn list_ecs_clusters(&self, _s: &Scope<'_>) -> Result<Vec<EcsCluster>, AppError> {
        self.note("list_ecs_clusters");
        let g = lock(&self.containers);
        g.fail("ecs:ListClusters")
            .map_or_else(|| Ok(g.clusters.clone()), Err)
    }

    async fn list_ecs_services(
        &self,
        _s: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EcsService>, AppError> {
        self.note("list_ecs_services");
        let g = lock(&self.containers);
        g.fail("ecs:ListServices").map_or_else(
            || {
                Ok(g.services
                    .iter()
                    .filter(|(c, _)| c == cluster)
                    .map(|(_, s)| s.clone())
                    .collect())
            },
            Err,
        )
    }

    async fn list_ecs_tasks(
        &self,
        _s: &Scope<'_>,
        _cluster: &str,
        service: &str,
    ) -> Result<Vec<EcsTask>, AppError> {
        self.note("list_ecs_tasks");
        let g = lock(&self.containers);
        g.fail("ecs:ListTasks").map_or_else(
            || {
                Ok(g.tasks
                    .iter()
                    .filter(|(s, _)| s == service)
                    .map(|(_, t)| t.clone())
                    .collect())
            },
            Err,
        )
    }

    async fn list_eks_clusters(&self, _s: &Scope<'_>) -> Result<Vec<EksCluster>, AppError> {
        self.note("list_eks_clusters");
        let g = lock(&self.containers);
        g.fail("eks:ListClusters")
            .map_or_else(|| Ok(g.eks_clusters.clone()), Err)
    }

    async fn list_eks_nodegroups(
        &self,
        _s: &Scope<'_>,
        _cluster: &str,
    ) -> Result<Vec<EksNodegroup>, AppError> {
        self.note("list_eks_nodegroups");
        let g = lock(&self.containers);
        g.fail("eks:DescribeNodegroup")
            .map_or_else(|| Ok(g.nodegroups.clone()), Err)
    }

    async fn list_eks_fargate_profiles(
        &self,
        _s: &Scope<'_>,
        _cluster: &str,
    ) -> Result<Vec<EksFargateProfile>, AppError> {
        self.note("list_eks_fargate_profiles");
        let g = lock(&self.containers);
        g.fail("eks:DescribeFargateProfile")
            .map_or_else(|| Ok(g.fargate.clone()), Err)
    }

    async fn list_eks_addons(
        &self,
        _s: &Scope<'_>,
        _cluster: &str,
    ) -> Result<Vec<EksAddon>, AppError> {
        self.note("list_eks_addons");
        let g = lock(&self.containers);
        g.fail("eks:DescribeAddon")
            .map_or_else(|| Ok(g.addons.clone()), Err)
    }
    async fn list_hosted_zones(&self, _s: &Scope<'_>) -> Result<Vec<HostedZone>, AppError> {
        self.note("list_hosted_zones");
        let g = lock(&self.dns);
        g.fail("route53:ListHostedZones")
            .map_or_else(|| Ok(g.zones.clone()), Err)
    }

    async fn get_hosted_zone_vpcs(
        &self,
        _s: &Scope<'_>,
        _zone_id: &str,
    ) -> Result<Vec<String>, AppError> {
        self.note("get_hosted_zone_vpcs");
        let g = lock(&self.dns);
        g.fail("route53:GetHostedZone").map_or_else(
            || Ok(vec!["vpc-0demo0000000000a (eu-west-1)".to_owned()]),
            Err,
        )
    }

    async fn list_record_sets(
        &self,
        _s: &Scope<'_>,
        _zone_id: &str,
    ) -> Result<Vec<DnsRecord>, AppError> {
        self.note("list_record_sets");
        let g = lock(&self.dns);
        g.fail("route53:ListResourceRecordSets")
            .map_or_else(|| Ok(g.records.clone()), Err)
    }

    async fn list_route53_profiles(&self, _s: &Scope<'_>) -> Result<Vec<Route53Profile>, AppError> {
        self.note("list_route53_profiles");
        let g = lock(&self.dns);
        g.fail("route53profiles:ListProfiles")
            .map_or_else(|| Ok(g.profiles.clone()), Err)
    }

    async fn list_resolver_rules(&self, _s: &Scope<'_>) -> Result<Vec<ResolverRule>, AppError> {
        self.note("list_resolver_rules");
        let g = lock(&self.dns);
        g.fail("route53resolver:ListResolverRules")
            .map_or_else(|| Ok(g.rules.clone()), Err)
    }

    async fn list_resolver_endpoints(
        &self,
        _s: &Scope<'_>,
    ) -> Result<Vec<ResolverEndpoint>, AppError> {
        self.note("list_resolver_endpoints");
        let g = lock(&self.dns);
        g.fail("route53resolver:ListResolverEndpoints")
            .map_or_else(|| Ok(g.endpoints.clone()), Err)
    }
    async fn describe_efs_file_systems(&self, _s: &Scope<'_>) -> Result<Vec<StorageFs>, AppError> {
        self.note("describe_efs_file_systems");
        let g = lock(&self.storage);
        g.fail("elasticfilesystem:DescribeFileSystems")
            .map_or_else(|| Ok(g.efs.clone()), Err)
    }
    async fn describe_fsx_file_systems(&self, _s: &Scope<'_>) -> Result<Vec<StorageFs>, AppError> {
        self.note("describe_fsx_file_systems");
        let g = lock(&self.storage);
        g.fail("fsx:DescribeFileSystems")
            .map_or_else(|| Ok(g.fsx.clone()), Err)
    }
    async fn describe_efs_mount_targets(
        &self,
        _s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.note("describe_efs_mount_targets");
        let g = lock(&self.storage);
        g.fail("elasticfilesystem:DescribeMountTargets")
            .map_or_else(|| Ok(g.kids(fs_id, "Mount target")), Err)
    }
    async fn describe_efs_access_points(
        &self,
        _s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.note("describe_efs_access_points");
        let g = lock(&self.storage);
        g.fail("elasticfilesystem:DescribeAccessPoints")
            .map_or_else(|| Ok(g.kids(fs_id, "Access point")), Err)
    }
    async fn describe_fsx_volumes(
        &self,
        _s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.note("describe_fsx_volumes");
        let g = lock(&self.storage);
        g.fail("fsx:DescribeVolumes")
            .map_or_else(|| Ok(g.kids(fs_id, "Volume")), Err)
    }
    async fn describe_fsx_svms(
        &self,
        _s: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        self.note("describe_fsx_svms");
        let g = lock(&self.storage);
        g.fail("fsx:DescribeStorageVirtualMachines")
            .map_or_else(|| Ok(g.kids(fs_id, "SVM")), Err)
    }
    async fn describe_db_clusters(&self, _scope: &Scope<'_>) -> Result<Vec<DbCluster>, AppError> {
        self.note("describe_db_clusters");
        let g = lock(&self.dbs);
        g.clusters_error
            .clone()
            .map_or_else(|| Ok(g.clusters.clone()), Err)
    }
    async fn describe_volumes(
        &self,
        _scope: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<Volume>, AppError> {
        self.disk_enter("describe_volumes")?;
        let g = lock(&self.disks);
        Ok(match g.volumes.get(instance_id) {
            Some(v) => v.clone(),
            None if g.demo_volumes => demo_volume_set(instance_id),
            None => Vec::new(),
        })
    }
    async fn describe_region_volumes(
        &self,
        _scope: &Scope<'_>,
    ) -> Result<Vec<RegionVolume>, AppError> {
        self.disk_enter("describe_region_volumes")?;
        let g = lock(&self.disks);
        let mut out: Vec<RegionVolume> = g
            .volumes
            .iter()
            .flat_map(|(instance, vols)| {
                vols.iter()
                    .map(move |v| region_volume(v.clone(), Some(instance)))
            })
            .collect();
        if g.demo_volumes {
            out.extend(
                demo_volume_set("i-0123456789abcdef0")
                    .into_iter()
                    .map(|v| region_volume(v, Some("i-0123456789abcdef0"))),
            );
            out.push(region_volume(
                Volume {
                    id: "vol-0fedcba9876543210".to_owned(),
                    device: None,
                    size_gib: 100,
                    volume_type: "gp2".to_owned(),
                    iops: Some(300),
                    throughput_mibps: None,
                    state: "available".to_owned(),
                },
                None,
            ));
        }
        Ok(out)
    }
    async fn put_dashboard(
        &self,
        _scope: &Scope<'_>,
        name: &str,
        body: &str,
    ) -> Result<(), AppError> {
        self.disk_enter("put_dashboard")?;
        lock(&self.disks)
            .dashboards
            .insert(name.to_owned(), body.to_owned());
        Ok(())
    }
    async fn delete_dashboard(&self, _scope: &Scope<'_>, name: &str) -> Result<(), AppError> {
        self.disk_enter("delete_dashboard")?;
        lock(&self.disks).dashboards.remove(name);
        Ok(())
    }

    async fn describe_instance_facts(
        &self,
        _s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Option<InstanceFacts>, AppError> {
        self.detail_enter("describe_instance_facts")?;
        let known = lock(&self.detail).is_known(instance_id);
        Ok(known.then(|| demo_facts(instance_id)))
    }
    async fn describe_image(
        &self,
        _s: &Scope<'_>,
        image_id: &str,
    ) -> Result<Option<AmiInfo>, AppError> {
        self.detail_enter("describe_image")?;
        let g = lock(&self.detail);
        Ok(match &g.image_override {
            Some(o) => o.clone(),
            None => demo_image(image_id),
        })
    }
    async fn describe_instance_volumes(
        &self,
        _s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<VolumeDetail>, AppError> {
        self.detail_enter("describe_instance_volumes")?;
        let known = lock(&self.detail).is_known(instance_id);
        Ok(if known {
            demo_volume_details(instance_id)
        } else {
            Vec::new()
        })
    }
    async fn describe_security_groups(
        &self,
        _s: &Scope<'_>,
        group_ids: &[String],
    ) -> Result<Vec<SecurityGroup>, AppError> {
        self.detail_enter("describe_security_groups")?;
        Ok(demo_groups(group_ids))
    }
    async fn describe_subnets(
        &self,
        _s: &Scope<'_>,
        subnet_ids: &[String],
    ) -> Result<Vec<SubnetInfo>, AppError> {
        self.detail_enter("describe_subnets")?;
        Ok(demo_subnets(subnet_ids))
    }
    async fn describe_instance_addresses(
        &self,
        _s: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<String>, AppError> {
        self.detail_enter("describe_instance_addresses")?;
        Ok(demo_addresses(instance_id))
    }
    async fn describe_instance_status(
        &self,
        _s: &Scope<'_>,
        _instance_id: &str,
    ) -> Result<Option<StatusChecks>, AppError> {
        self.detail_enter("describe_instance_status")?;
        Ok(Some(demo_status()))
    }
    async fn get_instance_recommendation(
        &self,
        _s: &Scope<'_>,
        instance_arn: &str,
    ) -> Result<Option<InstanceRecommendation>, AppError> {
        self.detail_enter("get_instance_recommendation")?;
        if let Some(o) = lock(&self.detail).rec_override.clone() {
            return Ok(o);
        }
        let id = instance_arn.rsplit('/').next().unwrap_or_default();
        demo_recommendation(id)
    }
    async fn get_volume_recommendations(
        &self,
        _s: &Scope<'_>,
        volume_arns: &[String],
    ) -> Result<Vec<VolumeRecommendation>, AppError> {
        self.detail_enter("get_volume_recommendations")?;
        Ok(demo_volume_recommendations(volume_arns))
    }
    async fn list_cloudfront_distributions(
        &self,
        _s: &Scope<'_>,
    ) -> Result<Vec<Distribution>, AppError> {
        let on = self.edge_enter("list_cloudfront_distributions")?;
        Ok(if on { demo_distributions() } else { Vec::new() })
    }
    async fn list_acm_certificates(
        &self,
        _s: &Scope<'_>,
        region: &str,
    ) -> Result<Vec<Certificate>, AppError> {
        let on = self.edge_enter("list_acm_certificates")?;
        Ok(if on {
            demo_certificates(region)
        } else {
            Vec::new()
        })
    }
    async fn describe_acm_certificate(
        &self,
        _s: &Scope<'_>,
        region: &str,
        arn: &str,
    ) -> Result<Certificate, AppError> {
        let on = self.edge_enter("describe_acm_certificate")?;
        demo_certificates(region)
            .into_iter()
            .find(|c| on && c.arn == arn)
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "Certificate not found", "", true))
    }
    async fn list_dynamodb_tables(&self, _s: &Scope<'_>) -> Result<Vec<String>, AppError> {
        self.note("list_dynamodb_tables");
        let on = lock(&self.data_stores).enter("list_dynamodb_tables")?;
        Ok(if on {
            demo_tables().into_iter().map(|t| t.name).collect()
        } else {
            Vec::new()
        })
    }
    async fn describe_dynamodb_table(
        &self,
        _s: &Scope<'_>,
        name: &str,
    ) -> Result<DynamoTable, AppError> {
        self.note("describe_dynamodb_table");
        let on = lock(&self.data_stores).enter("describe_dynamodb_table")?;
        demo_tables()
            .into_iter()
            .find(|t| on && t.name == name)
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "Table not found", "", true))
    }
    async fn dynamodb_table_extras(
        &self,
        _s: &Scope<'_>,
        name: &str,
        _arn: Option<&str>,
    ) -> Result<TableExtras, AppError> {
        self.note("dynamodb_table_extras");
        lock(&self.data_stores).enter("dynamodb_table_extras")?;
        Ok(demo_table_extras(name))
    }
    async fn list_s3_buckets(&self, _s: &Scope<'_>) -> Result<Vec<Bucket>, AppError> {
        self.note("list_s3_buckets");
        let on = lock(&self.data_stores).enter("list_s3_buckets")?;
        Ok(if on { demo_buckets() } else { Vec::new() })
    }
    async fn s3_bucket_region(&self, _s: &Scope<'_>, name: &str) -> Result<String, AppError> {
        self.note("s3_bucket_region");
        lock(&self.data_stores).enter("s3_bucket_region")?;
        demo_bucket_region(name)
    }
    async fn s3_bucket_detail(
        &self,
        _s: &Scope<'_>,
        region: &str,
        name: &str,
    ) -> Result<BucketDetail, AppError> {
        self.note("s3_bucket_detail");
        lock(&self.data_stores).enter("s3_bucket_detail")?;
        demo_bucket_detail(region, name)
    }
    async fn get_metric_data(
        &self,
        _s: &Scope<'_>,
        region: &str,
        queries: &[MetricQuery],
        start: i64,
        end: i64,
        period: u32,
    ) -> Result<Vec<MetricSeries>, AppError> {
        self.note("get_metric_data");
        let mut g = lock(&self.metrics);
        g.calls.push((region.to_owned(), queries.len(), period));
        if let Some(e) = g.error.clone() {
            return Err(e);
        }
        let step = i64::from(period.max(60));
        let n = usize::try_from(((end - start) / step).clamp(0, 1500)).unwrap_or(0);
        Ok(queries
            .iter()
            .enumerate()
            .map(|(k, q)| {
                let none = g.empty || q.metric_name.contains("ReplicaLag");
                let mut s = MetricSeries {
                    query_id: q.id.clone(),
                    label: q.label.clone(),
                    ..MetricSeries::default()
                };
                if !none {
                    for i in 0..n {
                        let x = f64::from(u32::try_from(i + k * 7).unwrap_or(0));
                        let wave = (x / 9.0).sin().abs();
                        let (base, scale) = match q.unit {
                            "percent" => (10.0, 40.0),
                            "bytes" => (1.0e6, 9.0e6),
                            "seconds" => (0.001, 0.004),
                            _ => (5.0, 95.0),
                        };
                        s.timestamps
                            .push(start + step * i64::from(u32::try_from(i).unwrap_or(0)));
                        s.values.push(base + scale * wave);
                    }
                }
                s
            })
            .collect())
    }
    async fn describe_config_aggregators(
        &self,
        _s: &Scope<'_>,
    ) -> Result<Vec<Aggregator>, AppError> {
        self.note("describe_config_aggregators");
        let g = lock(&self.inventory);
        g.fail("config:DescribeConfigurationAggregators")
            .map_or_else(|| Ok(g.aggregators.clone()), Err)
    }

    async fn aggregate_resource_counts(
        &self,
        _s: &Scope<'_>,
        aggregator: &str,
        group: CountGroup,
        filter: &CountFilter,
    ) -> Result<Vec<ResourceCount>, AppError> {
        self.note("aggregate_resource_counts");
        lock(&self.inventory).counts(aggregator, group, filter)
    }

    async fn select_aggregate_resource_config(
        &self,
        _s: &Scope<'_>,
        aggregator: &str,
        query: &str,
        limit: u32,
        next_token: Option<&str>,
    ) -> Result<ConfigQueryPage, AppError> {
        self.note("select_aggregate_resource_config");
        lock(&self.inventory).select(aggregator, query, limit, next_token)
    }

    async fn get_aggregate_resource_config(
        &self,
        _s: &Scope<'_>,
        aggregator: &str,
        key: &ResourceKey,
    ) -> Result<serde_json::Value, AppError> {
        self.note("get_aggregate_resource_config");
        lock(&self.inventory).item(aggregator, key)
    }
    async fn list_automation_documents(
        &self,
        _s: &Scope<'_>,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        self.note("list_automation_documents");
        let account = self.identity.account_id.clone();
        lock(&self.automation).list_docs(&account, owner, next_token)
    }
    async fn list_command_documents(
        &self,
        _s: &Scope<'_>,
        owner: DocOwner,
        next_token: Option<&str>,
    ) -> Result<AutomationDocsPage, AppError> {
        self.note("list_command_documents");
        let account = self.identity.account_id.clone();
        lock(&self.automation).list_command_docs(&account, owner, next_token)
    }
    async fn describe_command_document(
        &self,
        _s: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> Result<AutomationDocument, AppError> {
        self.note("describe_command_document");
        lock(&self.automation).describe_command(name, version)
    }
    async fn describe_automation_document(
        &self,
        _s: &Scope<'_>,
        name: &str,
        version: &str,
    ) -> Result<AutomationDocument, AppError> {
        self.note("describe_automation_document");
        lock(&self.automation).describe(name, version)
    }
    async fn start_automation_execution(
        &self,
        _s: &Scope<'_>,
        request: &StartAutomationRequest,
    ) -> Result<String, AppError> {
        self.note("start_automation_execution");
        lock(&self.automation).start(request)
    }
    async fn get_automation_execution(
        &self,
        _s: &Scope<'_>,
        execution_id: &str,
    ) -> Result<AutomationExecution, AppError> {
        self.note("get_automation_execution");
        lock(&self.automation).get(execution_id)
    }
    async fn describe_automation_step_executions(
        &self,
        _s: &Scope<'_>,
        execution_id: &str,
        next_token: Option<&str>,
    ) -> Result<AutomationStepsPage, AppError> {
        self.note("describe_automation_step_executions");
        lock(&self.automation).steps(execution_id, next_token)
    }
    async fn list_automation_executions(
        &self,
        _s: &Scope<'_>,
        request: &ListAutomationExecutionsRequest,
    ) -> Result<AutomationExecutionsPage, AppError> {
        self.note("list_automation_executions");
        lock(&self.automation).list(request)
    }
    async fn stop_automation_execution(
        &self,
        _s: &Scope<'_>,
        execution_id: &str,
    ) -> Result<(), AppError> {
        self.note("stop_automation_execution");
        lock(&self.automation).stop(execution_id)
    }
}

/// Runtime-free cooperative yield (core has no async runtime dependency).
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}
