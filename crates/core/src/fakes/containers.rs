//! Container state of `FakeAws` (M13): scripted ECS and EKS data, error injection keyed by IAM
//! action name, and the demo data (a healthy cluster, a degraded service with unhealthy and
//! stopped tasks and a failed deployment, an EKS cluster with node groups, Fargate and add-ons).
use crate::domain::container::{
    EcsCluster, EcsContainer, EcsDeployment, EcsService, EcsTask, EksAddon, EksCluster,
    EksFargateProfile, EksNodegroup,
};
use crate::error::AppError;

#[derive(Default)]
pub(super) struct ContainerState {
    pub clusters: Vec<EcsCluster>,
    /// `(cluster, service)`.
    pub services: Vec<(String, EcsService)>,
    /// `(service name, task)`.
    pub tasks: Vec<(String, EcsTask)>,
    pub eks_clusters: Vec<EksCluster>,
    pub nodegroups: Vec<EksNodegroup>,
    pub fargate: Vec<EksFargateProfile>,
    pub addons: Vec<EksAddon>,
    pub errors: Vec<(String, AppError)>,
}

impl ContainerState {
    pub fn fail(&self, action: &str) -> Option<AppError> {
        self.errors
            .iter()
            .find(|(a, _)| a == action)
            .map(|(_, e)| e.clone())
    }
}

fn s(v: &str) -> String {
    v.to_owned()
}

fn svc(name: &str, desired: u32, running: u32, pending: u32) -> EcsService {
    EcsService {
        name: s(name),
        status: s("ACTIVE"),
        launch: s("FARGATE"),
        desired,
        running,
        pending,
        task_definition: Some(format!("{name}:7")),
        load_balancers: vec![format!("{name}-tg (app:8080)")],
        subnets: vec![s("subnet-0demo000000000a1"), s("subnet-0demo000000000b1")],
        security_groups: vec![s("sg-0demo0000000001")],
        public_ip: Some(s("DISABLED")),
        ..EcsService::default()
    }
}

fn deployment(id: &str, status: &str, state: &str, desired: u32, running: u32) -> EcsDeployment {
    EcsDeployment {
        id: s(id),
        status: s(status),
        rollout_state: Some(s(state)),
        desired,
        running,
        ..EcsDeployment::default()
    }
}

fn task(id: &str, last: &str, desired: &str, health: &str, rev: u32) -> EcsTask {
    EcsTask {
        id: s(id),
        last_status: s(last),
        desired_status: s(desired),
        health: s(health),
        containers: vec![EcsContainer {
            name: s("app"),
            status: Some(s(last)),
            health: Some(s(health)),
            exit_code: None,
        }],
        started_at: Some(s("2026-12-14T08:00:00Z")),
        availability_zone: Some(s("eu-west-1a")),
        private_ip: Some(s("10.0.1.25")),
        task_definition: Some(format!("app:{rev}")),
        ..EcsTask::default()
    }
}

pub(super) fn demo_containers() -> ContainerState {
    let clusters = vec![
        EcsCluster {
            name: s("prod-apps"),
            status: s("ACTIVE"),
            active_services: 2,
            running_tasks: 4,
            pending_tasks: 0,
            container_instances: 0,
            capacity_providers: vec![s("FARGATE"), s("FARGATE_SPOT")],
            container_insights: Some(s("enabled")),
            tags: vec![s("env=prod")],
        },
        EcsCluster {
            name: s("batch"),
            status: s("ACTIVE"),
            active_services: 0,
            container_insights: Some(s("disabled")),
            ..EcsCluster::default()
        },
    ];
    let mut web = svc("web", 3, 3, 0);
    web.deployments = vec![deployment("ecs-svc/1001", "PRIMARY", "COMPLETED", 3, 3)];
    web.events = vec![s("(service web) has reached a steady state.")];
    let mut payments = svc("payments", 3, 1, 1);
    payments.deployments = vec![
        deployment("ecs-svc/2002", "PRIMARY", "FAILED", 3, 1),
        deployment("ecs-svc/2001", "ACTIVE", "COMPLETED", 3, 1),
    ];
    payments.deployments[0].rollout_reason =
        Some(s("tasks failed to start: essential container exited"));
    payments.deployments[0].failed_tasks = 4;
    payments.events = vec![
        s("(service payments) deployment failed: tasks failed to start."),
        s("(service payments) was unable to place a task."),
    ];
    let mut stopped = task("c3d4e5f6a7b8", "STOPPED", "STOPPED", "UNKNOWN", 8);
    stopped.stopped_reason = Some(s("Essential container in task exited"));
    stopped.stopped_at = Some(s("2026-12-14T09:10:00Z"));
    stopped.containers[0].exit_code = Some(1);
    let tasks = vec![
        (
            s("web"),
            task("a1b2c3d4e5f6", "RUNNING", "RUNNING", "HEALTHY", 7),
        ),
        (
            s("web"),
            task("a1b2c3d4e5f7", "RUNNING", "RUNNING", "HEALTHY", 7),
        ),
        (
            s("web"),
            task("a1b2c3d4e5f8", "RUNNING", "RUNNING", "HEALTHY", 7),
        ),
        (
            s("payments"),
            task("b2c3d4e5f6a7", "RUNNING", "RUNNING", "UNHEALTHY", 7),
        ),
        (
            s("payments"),
            task("b2c3d4e5f6a8", "PENDING", "RUNNING", "UNKNOWN", 8),
        ),
        (s("payments"), stopped),
    ];
    let eks = EksCluster {
        name: s("platform"),
        status: s("ACTIVE"),
        version: Some(s("1.31")),
        platform_version: Some(s("eks.12")),
        endpoint: Some(s("https://ABCDEF0123456789.gr7.eu-west-1.eks.example.test")),
        public_access: false,
        private_access: true,
        vpc_id: Some(s("vpc-0demo0000000000a")),
        subnets: vec![s("subnet-0demo000000000a1"), s("subnet-0demo000000000b1")],
        security_groups: vec![s("sg-0demo0000000002")],
        logging: vec![s("api"), s("audit")],
        tags: vec![s("env=prod")],
        health_issues: Vec::new(),
    };
    let nodegroups = vec![
        EksNodegroup {
            name: s("general"),
            status: s("ACTIVE"),
            instance_types: vec![s("m6i.large")],
            capacity_type: Some(s("ON_DEMAND")),
            desired: Some(3),
            min: Some(2),
            max: Some(6),
            ami_type: Some(s("AL2023_x86_64_STANDARD")),
            release_version: Some(s("1.31.2-20261201")),
            health_issues: Vec::new(),
        },
        EksNodegroup {
            name: s("spot-workers"),
            status: s("DEGRADED"),
            instance_types: vec![s("m5.large"), s("m5a.large")],
            capacity_type: Some(s("SPOT")),
            desired: Some(2),
            min: Some(0),
            max: Some(10),
            ami_type: Some(s("AL2023_x86_64_STANDARD")),
            release_version: Some(s("1.31.2-20261201")),
            health_issues: vec![s("AsgInstanceLaunchFailures: could not launch instances")],
        },
    ];
    let fargate = vec![EksFargateProfile {
        name: s("serverless"),
        status: s("ACTIVE"),
        selectors: vec![s("batch (tier=jobs)")],
        subnets: vec![s("subnet-0demo000000000a1")],
    }];
    let addons = vec![
        EksAddon {
            name: s("vpc-cni"),
            version: Some(s("v1.19.0-eksbuild.1")),
            status: s("ACTIVE"),
            health_issues: Vec::new(),
        },
        EksAddon {
            name: s("coredns"),
            version: Some(s("v1.11.3-eksbuild.1")),
            status: s("DEGRADED"),
            health_issues: vec![s("InsufficientNumberOfReplicas: replicas are not ready")],
        },
    ];
    ContainerState {
        clusters,
        services: vec![(s("prod-apps"), web), (s("prod-apps"), payments)],
        tasks,
        eks_clusters: vec![eks],
        nodegroups,
        fargate,
        addons,
        errors: Vec::new(),
    }
}
