//! Display structs of the Containers screens (M13, B83). Every text came from AWS and goes
//! through `redact` here. Task health badges and service problems are computed in `core`.
use serde::Serialize;
use spice_core::domain::container::{
    service_problems, summarize_tasks, task_problems, EcsCluster, EcsContainer, EcsDeployment,
    EcsService, EcsTask, EksAddon, EksCluster, EksFargateProfile, EksNodegroup, TaskSummary,
};
use spice_core::redact::{redact, redact_name};
use spice_core::services::containers::{
    EcsClusterListing, EcsServiceListing, EcsTaskListing, EksClusterListing, EksDetail,
};
use ts_rs::TS;

fn r(s: &str) -> String {
    redact_name(s)
}
fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact_name)
}
fn rv(v: &[String]) -> Vec<String> {
    v.iter().map(|s| redact_name(s)).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsClusterDto {
    pub name: String,
    pub status: String,
    pub active_services: u32,
    pub running_tasks: u32,
    pub pending_tasks: u32,
    pub container_instances: u32,
    pub capacity_providers: Vec<String>,
    pub container_insights: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsClusterListDto {
    pub items: Vec<EcsClusterDto>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsDeploymentDto {
    pub id: String,
    pub status: String,
    pub rollout_state: Option<String>,
    pub rollout_reason: Option<String>,
    pub desired: u32,
    pub running: u32,
    pub pending: u32,
    pub failed_tasks: u32,
    pub task_definition: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsServiceDto {
    pub name: String,
    pub status: String,
    pub launch: String,
    pub desired: u32,
    pub running: u32,
    pub pending: u32,
    pub task_definition: Option<String>,
    pub deployments: Vec<EcsDeploymentDto>,
    pub load_balancers: Vec<String>,
    pub subnets: Vec<String>,
    pub security_groups: Vec<String>,
    pub public_ip: Option<String>,
    pub events: Vec<String>,
    /// Why the service needs attention, from the service data (empty when it does not).
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsServiceListDto {
    pub items: Vec<EcsServiceDto>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsContainerDto {
    pub name: String,
    pub status: Option<String>,
    pub health: Option<String>,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsTaskDto {
    pub id: String,
    pub last_status: String,
    pub desired_status: String,
    pub health: String,
    pub containers: Vec<EcsContainerDto>,
    pub stopped_reason: Option<String>,
    pub started_at: Option<String>,
    pub stopped_at: Option<String>,
    pub availability_zone: Option<String>,
    pub private_ip: Option<String>,
    pub task_definition: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TaskSummaryDto {
    pub healthy: u32,
    pub unhealthy: u32,
    pub unknown: u32,
    pub pending: u32,
    pub stopped_recently: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EcsTaskListDto {
    pub items: Vec<EcsTaskDto>,
    pub summary: TaskSummaryDto,
    /// Problems of the service including unhealthy tasks. Empty when `service` was not found.
    pub problems: Vec<String>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EksClusterDto {
    pub name: String,
    pub status: String,
    pub version: Option<String>,
    pub platform_version: Option<String>,
    pub endpoint: Option<String>,
    pub public_access: bool,
    pub private_access: bool,
    pub vpc_id: Option<String>,
    pub subnets: Vec<String>,
    pub security_groups: Vec<String>,
    pub logging: Vec<String>,
    pub tags: Vec<String>,
    pub health_issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EksClusterListDto {
    pub items: Vec<EksClusterDto>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EksNodegroupDto {
    pub name: String,
    pub status: String,
    pub instance_types: Vec<String>,
    pub capacity_type: Option<String>,
    pub desired: Option<u32>,
    pub min: Option<u32>,
    pub max: Option<u32>,
    pub ami_type: Option<String>,
    pub release_version: Option<String>,
    pub health_issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EksFargateProfileDto {
    pub name: String,
    pub status: String,
    pub selectors: Vec<String>,
    pub subnets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EksAddonDto {
    pub name: String,
    pub version: Option<String>,
    pub status: String,
    pub health_issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EksDetailDto {
    pub nodegroups: Vec<EksNodegroupDto>,
    pub nodegroups_note: Option<String>,
    pub fargate: Vec<EksFargateProfileDto>,
    pub fargate_note: Option<String>,
    pub addons: Vec<EksAddonDto>,
    pub addons_note: Option<String>,
}

impl From<&EcsCluster> for EcsClusterDto {
    fn from(c: &EcsCluster) -> Self {
        Self {
            name: r(&c.name),
            status: r(&c.status),
            active_services: c.active_services,
            running_tasks: c.running_tasks,
            pending_tasks: c.pending_tasks,
            container_instances: c.container_instances,
            capacity_providers: rv(&c.capacity_providers),
            container_insights: ro(&c.container_insights),
            tags: rv(&c.tags),
        }
    }
}

impl From<&EcsClusterListing> for EcsClusterListDto {
    fn from(l: &EcsClusterListing) -> Self {
        Self {
            items: l.items.iter().map(EcsClusterDto::from).collect(),
            denied: l.denied.as_deref().map(redact),
        }
    }
}

impl From<&EcsDeployment> for EcsDeploymentDto {
    fn from(d: &EcsDeployment) -> Self {
        Self {
            id: r(&d.id),
            status: r(&d.status),
            rollout_state: ro(&d.rollout_state),
            rollout_reason: ro(&d.rollout_reason),
            desired: d.desired,
            running: d.running,
            pending: d.pending,
            failed_tasks: d.failed_tasks,
            task_definition: ro(&d.task_definition),
        }
    }
}

impl From<&EcsService> for EcsServiceDto {
    fn from(s: &EcsService) -> Self {
        Self {
            name: r(&s.name),
            status: r(&s.status),
            launch: r(&s.launch),
            desired: s.desired,
            running: s.running,
            pending: s.pending,
            task_definition: ro(&s.task_definition),
            deployments: s.deployments.iter().map(EcsDeploymentDto::from).collect(),
            load_balancers: rv(&s.load_balancers),
            subnets: rv(&s.subnets),
            security_groups: rv(&s.security_groups),
            public_ip: ro(&s.public_ip),
            events: rv(&s.events),
            problems: rv(&service_problems(s)),
        }
    }
}

impl From<&EcsServiceListing> for EcsServiceListDto {
    fn from(l: &EcsServiceListing) -> Self {
        Self {
            items: l.items.iter().map(EcsServiceDto::from).collect(),
            denied: l.denied.as_deref().map(redact),
        }
    }
}

impl From<&EcsContainer> for EcsContainerDto {
    fn from(c: &EcsContainer) -> Self {
        Self {
            name: r(&c.name),
            status: ro(&c.status),
            health: ro(&c.health),
            exit_code: c.exit_code,
        }
    }
}

impl From<&EcsTask> for EcsTaskDto {
    fn from(t: &EcsTask) -> Self {
        Self {
            id: r(&t.id),
            last_status: r(&t.last_status),
            desired_status: r(&t.desired_status),
            health: r(&t.health),
            containers: t.containers.iter().map(EcsContainerDto::from).collect(),
            stopped_reason: ro(&t.stopped_reason),
            started_at: ro(&t.started_at),
            stopped_at: ro(&t.stopped_at),
            availability_zone: ro(&t.availability_zone),
            private_ip: ro(&t.private_ip),
            task_definition: ro(&t.task_definition),
        }
    }
}

impl From<TaskSummary> for TaskSummaryDto {
    fn from(s: TaskSummary) -> Self {
        Self {
            healthy: s.healthy,
            unhealthy: s.unhealthy,
            unknown: s.unknown,
            pending: s.pending,
            stopped_recently: s.stopped_recently,
        }
    }
}

impl From<&EcsTaskListing> for EcsTaskListDto {
    fn from(l: &EcsTaskListing) -> Self {
        let summary = summarize_tasks(&l.items);
        Self {
            items: l.items.iter().map(EcsTaskDto::from).collect(),
            summary: summary.into(),
            problems: rv(&task_problems(&summary)),
            denied: l.denied.as_deref().map(redact),
        }
    }
}
impl From<&EksCluster> for EksClusterDto {
    fn from(c: &EksCluster) -> Self {
        Self {
            name: r(&c.name),
            status: r(&c.status),
            version: ro(&c.version),
            platform_version: ro(&c.platform_version),
            endpoint: ro(&c.endpoint),
            public_access: c.public_access,
            private_access: c.private_access,
            vpc_id: ro(&c.vpc_id),
            subnets: rv(&c.subnets),
            security_groups: rv(&c.security_groups),
            logging: rv(&c.logging),
            tags: rv(&c.tags),
            health_issues: rv(&c.health_issues),
        }
    }
}

impl From<&EksClusterListing> for EksClusterListDto {
    fn from(l: &EksClusterListing) -> Self {
        Self {
            items: l.items.iter().map(EksClusterDto::from).collect(),
            denied: l.denied.as_deref().map(redact),
        }
    }
}

impl From<&EksNodegroup> for EksNodegroupDto {
    fn from(n: &EksNodegroup) -> Self {
        Self {
            name: r(&n.name),
            status: r(&n.status),
            instance_types: rv(&n.instance_types),
            capacity_type: ro(&n.capacity_type),
            desired: n.desired,
            min: n.min,
            max: n.max,
            ami_type: ro(&n.ami_type),
            release_version: ro(&n.release_version),
            health_issues: rv(&n.health_issues),
        }
    }
}

impl From<&EksFargateProfile> for EksFargateProfileDto {
    fn from(f: &EksFargateProfile) -> Self {
        Self {
            name: r(&f.name),
            status: r(&f.status),
            selectors: rv(&f.selectors),
            subnets: rv(&f.subnets),
        }
    }
}

impl From<&EksAddon> for EksAddonDto {
    fn from(a: &EksAddon) -> Self {
        Self {
            name: r(&a.name),
            version: ro(&a.version),
            status: r(&a.status),
            health_issues: rv(&a.health_issues),
        }
    }
}

impl From<&EksDetail> for EksDetailDto {
    fn from(d: &EksDetail) -> Self {
        Self {
            nodegroups: d.nodegroups.iter().map(EksNodegroupDto::from).collect(),
            nodegroups_note: d.nodegroups_note.as_deref().map(redact),
            fargate: d.fargate.iter().map(EksFargateProfileDto::from).collect(),
            fargate_note: d.fargate_note.as_deref().map(redact),
            addons: d.addons.iter().map(EksAddonDto::from).collect(),
            addons_note: d.addons_note.as_deref().map(redact),
        }
    }
}
