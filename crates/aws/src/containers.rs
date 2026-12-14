//! Container calls (M13, B83): ECS clusters, services and tasks, EKS clusters, node groups,
//! Fargate profiles and add-ons. All paged, all with the read client. Read-only: AWS APIs only,
//! no Kubernetes API, no kubeconfig.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_ecs as ecs;
use aws_sdk_eks as eks;
use aws_smithy_types::date_time::Format;
use aws_smithy_types::DateTime;
use core::domain::container::{
    short_id, EcsCluster, EcsContainer, EcsDeployment, EcsService, EcsTask, EksAddon, EksCluster,
    EksFargateProfile, EksNodegroup,
};
use core::error::AppError;
use core::ports::Scope;

/// IAM actions of the containers module, for documentation only.
pub const CONTAINER_ACTIONS: &[&str] = &[
    "ecs:ListClusters",
    "ecs:DescribeClusters",
    "ecs:ListServices",
    "ecs:DescribeServices",
    "ecs:ListTasks",
    "ecs:DescribeTasks",
    "eks:ListClusters",
    "eks:DescribeCluster",
    "eks:ListNodegroups",
    "eks:DescribeNodegroup",
    "eks:ListFargateProfiles",
    "eks:DescribeFargateProfile",
    "eks:ListAddons",
    "eks:DescribeAddon",
];

const MAX_ITEMS: usize = 1000;
const MAX_TASKS: usize = 300;
const SERVICE_BATCH: usize = 10;
const TASK_BATCH: usize = 100;
const MAX_EVENTS: usize = 10;

fn time(t: Option<&DateTime>) -> Option<String> {
    t.and_then(|t| t.fmt(Format::DateTime).ok())
}

fn count(n: i32) -> u32 {
    u32::try_from(n).unwrap_or(0)
}

fn opt_count(n: Option<i32>) -> Option<u32> {
    n.and_then(|v| u32::try_from(v).ok())
}

fn ecs_tags(list: &[ecs::types::Tag]) -> Vec<String> {
    list.iter()
        .map(|t| {
            format!(
                "{}={}",
                t.key().unwrap_or_default(),
                t.value().unwrap_or_default()
            )
        })
        .collect()
}

fn map_ecs_cluster(c: &ecs::types::Cluster) -> EcsCluster {
    EcsCluster {
        name: c.cluster_name().unwrap_or_default().to_owned(),
        status: c.status().unwrap_or_default().to_owned(),
        active_services: count(c.active_services_count()),
        running_tasks: count(c.running_tasks_count()),
        pending_tasks: count(c.pending_tasks_count()),
        container_instances: count(c.registered_container_instances_count()),
        capacity_providers: c.capacity_providers().to_vec(),
        container_insights: c
            .settings()
            .iter()
            .find(|s| s.name().is_some_and(|n| n.as_str() == "containerInsights"))
            .and_then(|s| s.value().map(str::to_owned)),
        tags: ecs_tags(c.tags()),
    }
}

fn map_deployment(d: &ecs::types::Deployment) -> EcsDeployment {
    EcsDeployment {
        id: d.id().unwrap_or_default().to_owned(),
        status: d.status().unwrap_or_default().to_owned(),
        rollout_state: d.rollout_state().map(|r| r.as_str().to_owned()),
        rollout_reason: d
            .rollout_state_reason()
            .filter(|r| !r.is_empty())
            .map(str::to_owned),
        desired: count(d.desired_count()),
        running: count(d.running_count()),
        pending: count(d.pending_count()),
        failed_tasks: count(d.failed_tasks()),
        task_definition: d.task_definition().map(|t| short_id(t).to_owned()),
    }
}

fn launch_text(s: &ecs::types::Service) -> String {
    if let Some(l) = s.launch_type() {
        return l.as_str().to_owned();
    }
    let items: Vec<String> = s
        .capacity_provider_strategy()
        .iter()
        .map(|c| {
            format!(
                "{} (weight {}, base {})",
                c.capacity_provider(),
                c.weight(),
                c.base()
            )
        })
        .collect();
    items.join(", ")
}

fn map_ecs_service(s: &ecs::types::Service) -> EcsService {
    let vpc = s
        .network_configuration()
        .and_then(|n| n.awsvpc_configuration());
    EcsService {
        name: s.service_name().unwrap_or_default().to_owned(),
        status: s.status().unwrap_or_default().to_owned(),
        launch: launch_text(s),
        desired: count(s.desired_count()),
        running: count(s.running_count()),
        pending: count(s.pending_count()),
        task_definition: s.task_definition().map(|t| short_id(t).to_owned()),
        deployments: s.deployments().iter().map(map_deployment).collect(),
        load_balancers: s
            .load_balancers()
            .iter()
            .map(|l| {
                let target = l
                    .target_group_arn()
                    .map(short_id)
                    .or(l.load_balancer_name())
                    .unwrap_or_default();
                match (l.container_name(), l.container_port()) {
                    (Some(c), Some(p)) => format!("{target} ({c}:{p})"),
                    _ => target.to_owned(),
                }
            })
            .collect(),
        subnets: vpc.map(|v| v.subnets().to_vec()).unwrap_or_default(),
        security_groups: vpc
            .map(|v| v.security_groups().to_vec())
            .unwrap_or_default(),
        public_ip: vpc.and_then(|v| v.assign_public_ip().map(|a| a.as_str().to_owned())),
        events: s
            .events()
            .iter()
            .take(MAX_EVENTS)
            .filter_map(|e| e.message().map(str::to_owned))
            .collect(),
    }
}

fn map_ecs_task(t: &ecs::types::Task) -> EcsTask {
    let containers: Vec<EcsContainer> = t
        .containers()
        .iter()
        .map(|c| EcsContainer {
            name: c.name().unwrap_or_default().to_owned(),
            status: c.last_status().map(str::to_owned),
            health: c.health_status().map(|h| h.as_str().to_owned()),
            exit_code: c.exit_code(),
        })
        .collect();
    let private_ip = t
        .containers()
        .iter()
        .flat_map(|c| c.network_interfaces())
        .find_map(|n| n.private_ipv4_address().map(str::to_owned))
        .or_else(|| {
            t.attachments()
                .iter()
                .flat_map(|a| a.details())
                .find(|d| d.name() == Some("privateIPv4Address"))
                .and_then(|d| d.value().map(str::to_owned))
        });
    EcsTask {
        id: t.task_arn().map(short_id).unwrap_or_default().to_owned(),
        last_status: t.last_status().unwrap_or_default().to_owned(),
        desired_status: t.desired_status().unwrap_or_default().to_owned(),
        health: t
            .health_status()
            .map_or_else(|| "UNKNOWN".to_owned(), |h| h.as_str().to_owned()),
        containers,
        stopped_reason: t.stopped_reason().map(str::to_owned),
        started_at: time(t.started_at()),
        stopped_at: time(t.stopped_at()),
        availability_zone: t.availability_zone().map(str::to_owned),
        private_ip,
        task_definition: t.task_definition_arn().map(|a| short_id(a).to_owned()),
    }
}

fn eks_tags(m: Option<&std::collections::HashMap<String, String>>) -> Vec<String> {
    let mut v: Vec<String> = m
        .map(|m| m.iter().map(|(k, v)| format!("{k}={v}")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn map_eks_cluster(c: &eks::types::Cluster) -> EksCluster {
    let vpc = c.resources_vpc_config();
    EksCluster {
        name: c.name().unwrap_or_default().to_owned(),
        status: c
            .status()
            .map(|s| s.as_str().to_owned())
            .unwrap_or_default(),
        version: c.version().map(str::to_owned),
        platform_version: c.platform_version().map(str::to_owned),
        endpoint: c.endpoint().map(str::to_owned),
        public_access: vpc.is_some_and(|v| v.endpoint_public_access()),
        private_access: vpc.is_some_and(|v| v.endpoint_private_access()),
        vpc_id: vpc.and_then(|v| v.vpc_id().map(str::to_owned)),
        subnets: vpc.map(|v| v.subnet_ids().to_vec()).unwrap_or_default(),
        security_groups: vpc
            .map(|v| v.security_group_ids().to_vec())
            .unwrap_or_default(),
        logging: c
            .logging()
            .map(|l| {
                l.cluster_logging()
                    .iter()
                    .filter(|s| s.enabled().unwrap_or(false))
                    .flat_map(|s| s.types().iter().map(|t| t.as_str().to_owned()))
                    .collect()
            })
            .unwrap_or_default(),
        tags: eks_tags(c.tags()),
        health_issues: c
            .health()
            .map(|h| {
                h.issues()
                    .iter()
                    .map(|i| {
                        format!(
                            "{}: {}",
                            i.code().map(|c| c.as_str()).unwrap_or_default(),
                            i.message().unwrap_or_default()
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn map_nodegroup(n: &eks::types::Nodegroup) -> EksNodegroup {
    let scaling = n.scaling_config();
    EksNodegroup {
        name: n.nodegroup_name().unwrap_or_default().to_owned(),
        status: n
            .status()
            .map(|s| s.as_str().to_owned())
            .unwrap_or_default(),
        instance_types: n.instance_types().to_vec(),
        capacity_type: n.capacity_type().map(|c| c.as_str().to_owned()),
        desired: scaling.and_then(|s| opt_count(s.desired_size())),
        min: scaling.and_then(|s| opt_count(s.min_size())),
        max: scaling.and_then(|s| opt_count(s.max_size())),
        ami_type: n.ami_type().map(|a| a.as_str().to_owned()),
        release_version: n.release_version().map(str::to_owned),
        health_issues: n
            .health()
            .map(|h| {
                h.issues()
                    .iter()
                    .map(|i| {
                        format!(
                            "{}: {}",
                            i.code().map(|c| c.as_str()).unwrap_or_default(),
                            i.message().unwrap_or_default()
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn map_fargate(f: &eks::types::FargateProfile) -> EksFargateProfile {
    EksFargateProfile {
        name: f.fargate_profile_name().unwrap_or_default().to_owned(),
        status: f
            .status()
            .map(|s| s.as_str().to_owned())
            .unwrap_or_default(),
        selectors: f
            .selectors()
            .iter()
            .map(|s| {
                let ns = s.namespace().unwrap_or("*");
                match s.labels() {
                    Some(l) if !l.is_empty() => {
                        let mut v: Vec<String> =
                            l.iter().map(|(k, v)| format!("{k}={v}")).collect();
                        v.sort();
                        format!("{ns} ({})", v.join(", "))
                    }
                    _ => ns.to_owned(),
                }
            })
            .collect(),
        subnets: f.subnets().to_vec(),
    }
}

fn map_addon(a: &eks::types::Addon) -> EksAddon {
    EksAddon {
        name: a.addon_name().unwrap_or_default().to_owned(),
        version: a.addon_version().map(str::to_owned),
        status: a
            .status()
            .map(|s| s.as_str().to_owned())
            .unwrap_or_default(),
        health_issues: a
            .health()
            .map(|h| {
                h.issues()
                    .iter()
                    .map(|i| {
                        format!(
                            "{}: {}",
                            i.code().map(|c| c.as_str()).unwrap_or_default(),
                            i.message().unwrap_or_default()
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

impl SdkAws {
    pub(crate) async fn do_list_ecs_clusters(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<EcsCluster>, AppError> {
        let client = ecs::Client::new(&self.sdk_config(scope));
        let mut arns: Vec<String> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_clusters()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("ecs:ListClusters", &e))?;
            arns.extend(page.cluster_arns().iter().cloned());
            token = page.next_token().map(str::to_owned);
            if token.is_none() || arns.len() >= MAX_ITEMS {
                break;
            }
        }
        let mut out = Vec::new();
        for batch in arns.chunks(100) {
            let d = client
                .describe_clusters()
                .set_clusters(Some(batch.to_vec()))
                .include(ecs::types::ClusterField::Settings)
                .include(ecs::types::ClusterField::Statistics)
                .include(ecs::types::ClusterField::Tags)
                .send()
                .await
                .map_err(|e| map_sdk_error("ecs:DescribeClusters", &e))?;
            out.extend(d.clusters().iter().map(map_ecs_cluster));
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    pub(crate) async fn do_list_ecs_services(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EcsService>, AppError> {
        let client = ecs::Client::new(&self.sdk_config(scope));
        let mut arns: Vec<String> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_services()
                .cluster(cluster)
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("ecs:ListServices", &e))?;
            arns.extend(page.service_arns().iter().cloned());
            token = page.next_token().map(str::to_owned);
            if token.is_none() || arns.len() >= MAX_ITEMS {
                break;
            }
        }
        let mut out = Vec::new();
        for batch in arns.chunks(SERVICE_BATCH) {
            let d = client
                .describe_services()
                .cluster(cluster)
                .set_services(Some(batch.to_vec()))
                .send()
                .await
                .map_err(|e| map_sdk_error("ecs:DescribeServices", &e))?;
            out.extend(d.services().iter().map(map_ecs_service));
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    pub(crate) async fn do_list_ecs_tasks(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
        service: &str,
    ) -> Result<Vec<EcsTask>, AppError> {
        let client = ecs::Client::new(&self.sdk_config(scope));
        let mut arns: Vec<String> = Vec::new();
        // Running tasks first, then the recently stopped ones (ECS keeps them for about an hour).
        for status in [
            ecs::types::DesiredStatus::Running,
            ecs::types::DesiredStatus::Stopped,
        ] {
            let mut token: Option<String> = None;
            loop {
                let page = client
                    .list_tasks()
                    .cluster(cluster)
                    .service_name(service)
                    .desired_status(status.clone())
                    .set_next_token(token.take())
                    .send()
                    .await
                    .map_err(|e| map_sdk_error("ecs:ListTasks", &e))?;
                arns.extend(page.task_arns().iter().cloned());
                token = page.next_token().map(str::to_owned);
                if token.is_none() || arns.len() >= MAX_TASKS {
                    break;
                }
            }
        }
        arns.truncate(MAX_TASKS);
        let mut out = Vec::new();
        for batch in arns.chunks(TASK_BATCH) {
            let d = client
                .describe_tasks()
                .cluster(cluster)
                .set_tasks(Some(batch.to_vec()))
                .send()
                .await
                .map_err(|e| map_sdk_error("ecs:DescribeTasks", &e))?;
            out.extend(d.tasks().iter().map(map_ecs_task));
        }
        Ok(out)
    }

    pub(crate) async fn do_list_eks_clusters(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<EksCluster>, AppError> {
        let client = eks::Client::new(&self.sdk_config(scope));
        let mut names: Vec<String> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_clusters()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:ListClusters", &e))?;
            names.extend(page.clusters().iter().cloned());
            token = page.next_token().map(str::to_owned);
            if token.is_none() || names.len() >= MAX_ITEMS {
                break;
            }
        }
        let mut out = Vec::new();
        for name in &names {
            let d = client
                .describe_cluster()
                .name(name)
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:DescribeCluster", &e))?;
            if let Some(c) = d.cluster() {
                out.push(map_eks_cluster(c));
            }
        }
        Ok(out)
    }

    pub(crate) async fn do_list_eks_nodegroups(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EksNodegroup>, AppError> {
        let client = eks::Client::new(&self.sdk_config(scope));
        let mut names: Vec<String> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_nodegroups()
                .cluster_name(cluster)
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:ListNodegroups", &e))?;
            names.extend(page.nodegroups().iter().cloned());
            token = page.next_token().map(str::to_owned);
            if token.is_none() || names.len() >= MAX_ITEMS {
                break;
            }
        }
        let mut out = Vec::new();
        for name in &names {
            let d = client
                .describe_nodegroup()
                .cluster_name(cluster)
                .nodegroup_name(name)
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:DescribeNodegroup", &e))?;
            if let Some(n) = d.nodegroup() {
                out.push(map_nodegroup(n));
            }
        }
        Ok(out)
    }

    pub(crate) async fn do_list_eks_fargate_profiles(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EksFargateProfile>, AppError> {
        let client = eks::Client::new(&self.sdk_config(scope));
        let mut names: Vec<String> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_fargate_profiles()
                .cluster_name(cluster)
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:ListFargateProfiles", &e))?;
            names.extend(page.fargate_profile_names().iter().cloned());
            token = page.next_token().map(str::to_owned);
            if token.is_none() || names.len() >= MAX_ITEMS {
                break;
            }
        }
        let mut out = Vec::new();
        for name in &names {
            let d = client
                .describe_fargate_profile()
                .cluster_name(cluster)
                .fargate_profile_name(name)
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:DescribeFargateProfile", &e))?;
            if let Some(f) = d.fargate_profile() {
                out.push(map_fargate(f));
            }
        }
        Ok(out)
    }

    pub(crate) async fn do_list_eks_addons(
        &self,
        scope: &Scope<'_>,
        cluster: &str,
    ) -> Result<Vec<EksAddon>, AppError> {
        let client = eks::Client::new(&self.sdk_config(scope));
        let mut names: Vec<String> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_addons()
                .cluster_name(cluster)
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:ListAddons", &e))?;
            names.extend(page.addons().iter().cloned());
            token = page.next_token().map(str::to_owned);
            if token.is_none() || names.len() >= MAX_ITEMS {
                break;
            }
        }
        let mut out = Vec::new();
        for name in &names {
            let d = client
                .describe_addon()
                .cluster_name(cluster)
                .addon_name(name)
                .send()
                .await
                .map_err(|e| map_sdk_error("eks:DescribeAddon", &e))?;
            if let Some(a) = d.addon() {
                out.push(map_addon(a));
            }
        }
        Ok(out)
    }
}
