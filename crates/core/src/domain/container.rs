//! Container data as read from AWS (M13, B83, ADR-0016): ECS clusters, services and tasks, EKS
//! clusters, node groups, Fargate profiles and add-ons. Plain data. Every text is untrusted.
//! The health summary and the problem rules live here so they are tested without AWS.
use serde::Serialize;

/// An ECS cluster (`DescribeClusters`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EcsCluster {
    pub name: String,
    pub status: String,
    pub active_services: u32,
    pub running_tasks: u32,
    pub pending_tasks: u32,
    pub container_instances: u32,
    pub capacity_providers: Vec<String>,
    /// `enabled`, `disabled` or `enhanced`; `None` when the setting is absent.
    pub container_insights: Option<String>,
    /// `key=value` entries.
    pub tags: Vec<String>,
}

/// One deployment of an ECS service.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EcsDeployment {
    pub id: String,
    /// `PRIMARY`, `ACTIVE` or `INACTIVE`.
    pub status: String,
    /// `COMPLETED`, `FAILED` or `IN_PROGRESS`.
    pub rollout_state: Option<String>,
    pub rollout_reason: Option<String>,
    pub desired: u32,
    pub running: u32,
    pub pending: u32,
    pub failed_tasks: u32,
    pub task_definition: Option<String>,
}

/// An ECS service (`DescribeServices`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EcsService {
    pub name: String,
    pub status: String,
    /// Launch type, or the capacity provider strategy as `provider (weight w, base b)` text.
    pub launch: String,
    pub desired: u32,
    pub running: u32,
    pub pending: u32,
    pub task_definition: Option<String>,
    pub deployments: Vec<EcsDeployment>,
    /// `target group or load balancer (container:port)` entries.
    pub load_balancers: Vec<String>,
    pub subnets: Vec<String>,
    pub security_groups: Vec<String>,
    /// `ENABLED` or `DISABLED` for awsvpc services.
    pub public_ip: Option<String>,
    /// Most recent first, at most 10.
    pub events: Vec<String>,
}

/// One container of an ECS task.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EcsContainer {
    pub name: String,
    pub status: Option<String>,
    pub health: Option<String>,
    pub exit_code: Option<i32>,
}

/// An ECS task (`DescribeTasks`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EcsTask {
    pub id: String,
    pub last_status: String,
    pub desired_status: String,
    /// `HEALTHY`, `UNHEALTHY` or `UNKNOWN`.
    pub health: String,
    pub containers: Vec<EcsContainer>,
    pub stopped_reason: Option<String>,
    pub started_at: Option<String>,
    pub stopped_at: Option<String>,
    pub availability_zone: Option<String>,
    pub private_ip: Option<String>,
    /// `family:revision`.
    pub task_definition: Option<String>,
}

/// Counts shown as badges on a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct TaskSummary {
    pub healthy: u32,
    pub unhealthy: u32,
    pub unknown: u32,
    pub pending: u32,
    pub stopped_recently: u32,
}

/// An EKS cluster (`DescribeCluster`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EksCluster {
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
    /// Log types that are enabled (`api`, `audit`, ...).
    pub logging: Vec<String>,
    pub tags: Vec<String>,
    /// `CODE: message` entries.
    pub health_issues: Vec<String>,
}

/// An EKS managed node group.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EksNodegroup {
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

/// An EKS Fargate profile.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EksFargateProfile {
    pub name: String,
    pub status: String,
    /// `namespace (label=value, ...)` entries.
    pub selectors: Vec<String>,
    pub subnets: Vec<String>,
}

/// An EKS add-on.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EksAddon {
    pub name: String,
    pub version: Option<String>,
    pub status: String,
    pub health_issues: Vec<String>,
}

/// Last path segment of an ARN or resource path (`cluster/name` and `family:1` stay readable).
pub fn short_id(arn: &str) -> &str {
    arn.rsplit('/').next().unwrap_or(arn)
}

/// Count the tasks by health. Stopped tasks only count as `stopped_recently`.
pub fn summarize_tasks(tasks: &[EcsTask]) -> TaskSummary {
    let mut s = TaskSummary::default();
    for t in tasks {
        match t.last_status.as_str() {
            "STOPPED" | "DEPROVISIONING" | "STOPPING" => s.stopped_recently += 1,
            "PROVISIONING" | "PENDING" | "ACTIVATING" => s.pending += 1,
            _ => match t.health.as_str() {
                "HEALTHY" => s.healthy += 1,
                "UNHEALTHY" => s.unhealthy += 1,
                _ => s.unknown += 1,
            },
        }
    }
    s
}

/// Why a service needs attention, from the service data alone (no task calls): fewer running
/// tasks than desired, or a failed deployment.
pub fn service_problems(s: &EcsService) -> Vec<String> {
    let mut out = Vec::new();
    if s.status != "ACTIVE" {
        out.push(format!("Status {}", s.status));
    }
    if s.running < s.desired {
        out.push(format!("Running {} below desired {}", s.running, s.desired));
    }
    for d in &s.deployments {
        if d.rollout_state.as_deref() == Some("FAILED") {
            out.push(format!("Deployment {} failed", d.id));
        }
    }
    out
}

/// Problems that only the task health shows.
pub fn task_problems(sum: &TaskSummary) -> Vec<String> {
    let mut out = Vec::new();
    if sum.unhealthy > 0 {
        out.push(format!("{} unhealthy task(s)", sum.unhealthy));
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    fn task(last: &str, health: &str) -> EcsTask {
        EcsTask {
            id: "t".into(),
            last_status: last.into(),
            health: health.into(),
            ..EcsTask::default()
        }
    }

    #[test]
    fn summarizes_task_health_without_counting_stopped_as_unknown() {
        let s = summarize_tasks(&[
            task("RUNNING", "HEALTHY"),
            task("RUNNING", "HEALTHY"),
            task("RUNNING", "UNHEALTHY"),
            task("RUNNING", "UNKNOWN"),
            task("PENDING", "UNKNOWN"),
            task("STOPPED", "UNKNOWN"),
        ]);
        assert_eq!(
            s,
            TaskSummary {
                healthy: 2,
                unhealthy: 1,
                unknown: 1,
                pending: 1,
                stopped_recently: 1
            }
        );
    }

    #[test]
    fn flags_low_running_count_and_failed_deployment() {
        let mut s = EcsService {
            name: "web".into(),
            status: "ACTIVE".into(),
            desired: 3,
            running: 3,
            ..EcsService::default()
        };
        assert!(service_problems(&s).is_empty());
        s.running = 1;
        s.deployments.push(EcsDeployment {
            id: "ecs-svc/1".into(),
            rollout_state: Some("FAILED".into()),
            ..EcsDeployment::default()
        });
        let p = service_problems(&s);
        assert_eq!(p.len(), 2);
        assert!(p[0].contains("below desired 3"));
        assert!(p[1].contains("failed"));
    }

    #[test]
    fn unhealthy_tasks_add_a_problem_in_the_detail() {
        let sum = summarize_tasks(&[task("RUNNING", "UNHEALTHY")]);
        assert_eq!(task_problems(&sum).len(), 1);
        assert!(task_problems(&TaskSummary::default()).is_empty());
    }
    #[test]
    fn shortens_arns() {
        assert_eq!(short_id("arn:aws:ecs:r:1:task/c/abc"), "abc");
        assert_eq!(short_id("web"), "web");
    }
}
