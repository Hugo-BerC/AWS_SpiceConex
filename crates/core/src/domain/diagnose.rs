//! Node reachability diagnosis (backlog B3). A pure function of facts the fleet load already
//! holds: no I/O, no clock, no AWS call. Every sentence comes from the closed tables in this
//! file. AWS-supplied text appears only as evidence values, which the app layer redacts and
//! bounds at the single exit to the UI.
use super::node::{NodeEvidence, NodeKind, ReadState};
use super::preflight::agent_warning;
use super::readiness::{PingStatus, Readiness};
use super::tunnel::TunnelMode;
use time::OffsetDateTime;

/// Longest agent version text kept in evidence.
pub const MAX_VERSION_EVIDENCE: usize = 40;
/// Evidence value when the last ping time is absent.
pub const NO_LAST_PING: &str = "no last ping time returned";
/// Age text for a last ping that is after the load time (clock skew).
pub const PING_AFTER_LOAD: &str = "last ping is after the load time";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Problem,
    Clear,
    Unknown,
    Note,
}

/// The eight checks, in the order they are reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Check {
    SsmRead,
    ManagedListing,
    Ec2State,
    Ping,
    AgentVersion,
    InstanceProfile,
    HybridScope,
    StartPermission,
}

impl Check {
    pub const ALL: [Check; 8] = [
        Check::SsmRead,
        Check::ManagedListing,
        Check::Ec2State,
        Check::Ping,
        Check::AgentVersion,
        Check::InstanceProfile,
        Check::HybridScope,
        Check::StartPermission,
    ];
    pub fn code(self) -> &'static str {
        match self {
            Check::SsmRead => "ssm_read",
            Check::ManagedListing => "managed_listing",
            Check::Ec2State => "ec2_state",
            Check::Ping => "ping",
            Check::AgentVersion => "agent_version",
            Check::InstanceProfile => "instance_profile",
            Check::HybridScope => "hybrid_scope",
            Check::StartPermission => "start_permission",
        }
    }
}

macro_rules! messages {
    ($($variant:ident => $text:expr),+ $(,)?) => {
        /// A fixed sentence. The only source of wording in a diagnosis.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum MsgCode { $($variant),+ }
        impl MsgCode {
            /// The closed message table.
            pub const ALL: &'static [MsgCode] = &[$(MsgCode::$variant),+];
            pub fn text(self) -> &'static str {
                match self { $(MsgCode::$variant => $text),+ }
            }
            /// Stable code, used by the UI contract and the troubleshooting guide.
            pub fn code(self) -> &'static str {
                match self { $(MsgCode::$variant => stringify!($variant)),+ }
            }
        }
    };
}

messages! {
    SsmReadClear => "The Systems Manager node list was read.",
    SsmReadUnknown => "Readiness is not known. ssm:DescribeInstanceInformation was denied. Connecting stays possible.",
    SsmReadUnknownWhy => "The app could not read the managed node list, so it cannot tell whether the SSM Agent is online.",
    ManagedClear => "Systems Manager lists this node.",
    ManagedProblem => "Consistent with: the instance is running but Systems Manager does not list it.",
    ManagedUnknown => "The app cannot tell whether Systems Manager lists this node.",
    ManagedUnknownWhy => "The managed node list was not read.",
    Ec2Clear => "The instance state is running.",
    Ec2Problem => "Consistent with: the instance is not in the running state.",
    Ec2Unknown => "No instance state is available for this node.",
    Ec2UnknownWhy => "ec2:DescribeInstances was denied or did not return this instance.",
    PingClear => "The SSM Agent reports Online.",
    PingProblem => "Consistent with: the SSM Agent has lost its connection (ConnectionLost).",
    PingUnknown => "The SSM Agent ping status is Inactive, which gives no detail.",
    PingUnknownWhy => "AWS marks this status as deprecated and no longer used.",
    AgentClear => "The SSM Agent version meets the tunnel minimums. This check covers tunnels only. No minimum is checked for shell sessions.",
    AgentProblemBoth => "Consistent with: the SSM Agent is older than the minimum for tunnels, for both port forwarding and remote-host forwarding. This check covers tunnels only.",
    AgentProblemRemoteHost => "Consistent with: the SSM Agent is older than the minimum for remote-host tunnels. Forwarding to a node port is not affected. This check covers tunnels only.",
    AgentUnknown => "The SSM Agent version could not be checked.",
    AgentUnknownWhy => "No agent version was returned, or it could not be read as a version number.",
    ProfileProblem => "Consistent with: no instance profile is attached to this instance. Default Host Management Configuration was not checked and may supply access.",
    ProfileUnknownAttached => "An instance profile is attached.",
    ProfileUnknownAttachedWhy => "Whether it grants Systems Manager access cannot be determined. The app does not read IAM.",
    ProfileUnknownNoData => "No instance profile data is available for this instance.",
    ProfileUnknownNoDataWhy => "The instance profile cannot be judged. Systems Manager readiness or the EC2 details are not known.",
    HybridNote => "EC2 checks do not apply to hybrid nodes: there is no instance state and no instance profile. The activation and the on-premises network are not visible to the app.",
    StartPermissionUnknown => "Not checked. If your role may not start sessions on this node, connecting shows the denied action.",
    StartPermissionUnknownWhy => "The app does not read IAM or simulate permissions.",
    HeadlineReady => "The node reports Ready.",
    HeadlineProblems => "Findings consistent with the node not being reachable were found in the loaded data.",
    HeadlineNothing => "The loaded data shows no cause. This does not mean the node is reachable.",
    NotCheckedSecurityGroups => "security groups and network ACLs",
    NotCheckedRoutes => "route tables and NAT",
    NotCheckedEndpoints => "VPC endpoints for ssm, ssmmessages and ec2messages",
    NotCheckedDns => "DNS",
    NotCheckedRole => "contents of the instance profile role",
    NotCheckedDhmc => "Default Host Management Configuration",
    NotCheckedStartPermission => "whether the caller may start sessions",
}

/// What the app did not look at, the same for every node.
pub const NOT_CHECKED: [MsgCode; 7] = [
    MsgCode::NotCheckedSecurityGroups,
    MsgCode::NotCheckedRoutes,
    MsgCode::NotCheckedEndpoints,
    MsgCode::NotCheckedDns,
    MsgCode::NotCheckedRole,
    MsgCode::NotCheckedDhmc,
    MsgCode::NotCheckedStartPermission,
];

/// Constant labels for evidence values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvLabel {
    DeniedAction,
    InstanceState,
    StateReason,
    LaunchTime,
    PingStatus,
    LastPing,
    LastPingAge,
    AgentVersion,
    Platform,
    InstanceProfile,
}

impl EvLabel {
    pub fn text(self) -> &'static str {
        match self {
            EvLabel::DeniedAction => "Denied action",
            EvLabel::InstanceState => "Instance state",
            EvLabel::StateReason => "State transition reason",
            EvLabel::LaunchTime => "Launch time (UTC)",
            EvLabel::PingStatus => "Ping status",
            EvLabel::LastPing => "Last ping (UTC)",
            EvLabel::LastPingAge => "Last ping before the fleet was loaded",
            EvLabel::AgentVersion => "Agent version",
            EvLabel::Platform => "Platform",
            EvLabel::InstanceProfile => "Instance profile",
        }
    }
}

/// The closed set of documentation links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocLink {
    Prerequisites,
    InstanceProfile,
    Troubleshooting,
    SsmAgent,
}

impl DocLink {
    pub const ALL: [DocLink; 4] = [
        DocLink::Prerequisites,
        DocLink::InstanceProfile,
        DocLink::Troubleshooting,
        DocLink::SsmAgent,
    ];
    pub fn url(self) -> &'static str {
        match self {
            DocLink::Prerequisites => {
                "https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-prerequisites.html"
            }
            DocLink::InstanceProfile => {
                "https://docs.aws.amazon.com/systems-manager/latest/userguide/setup-instance-permissions.html"
            }
            DocLink::Troubleshooting => {
                "https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-troubleshooting.html"
            }
            DocLink::SsmAgent => {
                "https://docs.aws.amazon.com/systems-manager/latest/userguide/ssm-agent.html"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub check: Check,
    pub status: Status,
    pub message: MsgCode,
    /// Present on every `Unknown` finding.
    pub why_unknown: Option<MsgCode>,
    /// `(label, value)`. The value is the only place AWS-supplied text appears.
    pub evidence: Vec<(EvLabel, String)>,
    pub link: Option<DocLink>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Headline {
    NodeIsReady,
    ProblemsFound(usize),
    NothingFoundInLoadedData,
}

impl Headline {
    /// The fixed sentence for this headline.
    pub fn message(self) -> MsgCode {
        match self {
            Headline::NodeIsReady => MsgCode::HeadlineReady,
            Headline::ProblemsFound(_) => MsgCode::HeadlineProblems,
            Headline::NothingFoundInLoadedData => MsgCode::HeadlineNothing,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    pub node_id: String,
    /// Unix seconds (UTC) when the fleet was loaded. Ages are computed against it.
    pub loaded_at: i64,
    pub headline: Headline,
    pub findings: Vec<Finding>,
    pub not_checked: [MsgCode; 7],
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// UTC time as `YYYY-MM-DD HH:MM`, or `unknown` when out of range.
pub fn utc_text(secs: i64) -> String {
    match OffsetDateTime::from_unix_timestamp(secs) {
        Ok(t) => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            t.year(),
            u8::from(t.month()),
            t.day(),
            t.hour(),
            t.minute()
        ),
        Err(_) => "unknown".to_owned(),
    }
}

fn age_text(loaded_at: i64, last_ping: i64) -> String {
    let secs = loaded_at.saturating_sub(last_ping);
    if secs < 0 {
        return PING_AFTER_LOAD.to_owned();
    }
    let (days, hours, minutes) = (secs / 86_400, (secs % 86_400) / 3_600, (secs % 3_600) / 60);
    if days > 0 {
        format!("{days} d {hours} h {minutes} min")
    } else if hours > 0 {
        format!("{hours} h {minutes} min")
    } else {
        format!("{minutes} min")
    }
}

fn ping_text(p: PingStatus) -> &'static str {
    match p {
        PingStatus::Online => "Online",
        PingStatus::ConnectionLost => "ConnectionLost",
        PingStatus::Inactive => "Inactive",
    }
}

fn finding(
    check: Check,
    status: Status,
    message: MsgCode,
    why_unknown: Option<MsgCode>,
    evidence: Vec<(EvLabel, String)>,
    link: Option<DocLink>,
) -> Finding {
    Finding {
        check,
        status,
        message,
        why_unknown,
        evidence,
        link,
    }
}

/// Compute the diagnosis of one row. Pure: the same input always gives the same output.
pub fn diagnose(ev: &NodeEvidence, loaded_at: i64) -> Diagnosis {
    let hybrid = ev.kind == NodeKind::Hybrid;
    let ssm_denied = matches!(ev.ssm_read, ReadState::Denied(_));
    let mut findings = vec![ssm_read(ev), managed_listing(ev, ssm_denied)];
    if !hybrid {
        findings.push(ec2_state(ev));
    }
    if ev.managed {
        if let Some(p) = ping(ev, loaded_at) {
            findings.push(p);
        }
        findings.push(agent_version(ev));
    }
    if !hybrid && !ev.managed {
        findings.push(instance_profile(ev, ssm_denied));
    }
    if hybrid {
        findings.push(finding(
            Check::HybridScope,
            Status::Note,
            MsgCode::HybridNote,
            None,
            Vec::new(),
            None,
        ));
    }
    findings.push(finding(
        Check::StartPermission,
        Status::Unknown,
        MsgCode::StartPermissionUnknown,
        Some(MsgCode::StartPermissionUnknownWhy),
        Vec::new(),
        None,
    ));
    let problems = findings
        .iter()
        .filter(|f| f.status == Status::Problem)
        .count();
    let headline = if ev.readiness == Readiness::Ready {
        Headline::NodeIsReady
    } else if problems > 0 {
        Headline::ProblemsFound(problems)
    } else {
        Headline::NothingFoundInLoadedData
    };
    Diagnosis {
        node_id: ev.id.clone(),
        loaded_at,
        headline,
        findings,
        not_checked: NOT_CHECKED,
    }
}

fn ssm_read(ev: &NodeEvidence) -> Finding {
    match ev.ssm_read {
        ReadState::Denied(action) => finding(
            Check::SsmRead,
            Status::Unknown,
            MsgCode::SsmReadUnknown,
            Some(MsgCode::SsmReadUnknownWhy),
            vec![(EvLabel::DeniedAction, action.to_owned())],
            Some(DocLink::Prerequisites),
        ),
        _ => finding(
            Check::SsmRead,
            Status::Clear,
            MsgCode::SsmReadClear,
            None,
            Vec::new(),
            None,
        ),
    }
}

fn managed_listing(ev: &NodeEvidence, ssm_denied: bool) -> Finding {
    let (status, message, why, link) = if ssm_denied {
        (
            Status::Unknown,
            MsgCode::ManagedUnknown,
            Some(MsgCode::ManagedUnknownWhy),
            None,
        )
    } else if ev.managed {
        (Status::Clear, MsgCode::ManagedClear, None, None)
    } else {
        (
            Status::Problem,
            MsgCode::ManagedProblem,
            None,
            Some(DocLink::Prerequisites),
        )
    };
    finding(
        Check::ManagedListing,
        status,
        message,
        why,
        Vec::new(),
        link,
    )
}

fn ec2_state(ev: &NodeEvidence) -> Finding {
    let Some(state) = ev.ec2_state.as_deref() else {
        let evidence = match ev.ec2_read {
            ReadState::Denied(a) => vec![(EvLabel::DeniedAction, a.to_owned())],
            _ => Vec::new(),
        };
        return finding(
            Check::Ec2State,
            Status::Unknown,
            MsgCode::Ec2Unknown,
            Some(MsgCode::Ec2UnknownWhy),
            evidence,
            None,
        );
    };
    let mut evidence = vec![(EvLabel::InstanceState, state.to_owned())];
    if state != "running" {
        if let Some(r) = ev.state_reason.as_deref().filter(|r| !r.is_empty()) {
            evidence.push((EvLabel::StateReason, r.to_owned()));
        }
        if let Some(t) = ev.launch_time {
            evidence.push((EvLabel::LaunchTime, utc_text(t)));
        }
        if let Some(p) = ev.ping {
            evidence.push((EvLabel::PingStatus, ping_text(p).to_owned()));
        }
    }
    let (status, message) = if state == "running" {
        (Status::Clear, MsgCode::Ec2Clear)
    } else {
        (Status::Problem, MsgCode::Ec2Problem)
    };
    finding(Check::Ec2State, status, message, None, evidence, None)
}

fn ping(ev: &NodeEvidence, loaded_at: i64) -> Option<Finding> {
    let p = ev.ping?;
    let mut evidence = vec![(EvLabel::PingStatus, ping_text(p).to_owned())];
    let (status, message, why, link) = match p {
        PingStatus::Online => (Status::Clear, MsgCode::PingClear, None, None),
        PingStatus::Inactive => (
            Status::Unknown,
            MsgCode::PingUnknown,
            Some(MsgCode::PingUnknownWhy),
            None,
        ),
        PingStatus::ConnectionLost => {
            match ev.last_ping {
                Some(t) => {
                    evidence.push((EvLabel::LastPing, utc_text(t)));
                    evidence.push((EvLabel::LastPingAge, age_text(loaded_at, t)));
                }
                None => evidence.push((EvLabel::LastPing, NO_LAST_PING.to_owned())),
            }
            (
                Status::Problem,
                MsgCode::PingProblem,
                None,
                Some(DocLink::Troubleshooting),
            )
        }
    };
    if p == PingStatus::Inactive {
        if let Some(t) = ev.last_ping {
            evidence.push((EvLabel::LastPing, utc_text(t)));
        }
    }
    Some(finding(Check::Ping, status, message, why, evidence, link))
}

fn agent_version(ev: &NodeEvidence) -> Finding {
    let version = ev.agent_version.as_deref().unwrap_or("");
    let mut evidence = Vec::new();
    if !version.is_empty() {
        evidence.push((EvLabel::AgentVersion, cut(version, MAX_VERSION_EVIDENCE)));
    }
    if let Some(p) = ev.platform_type.as_deref().filter(|p| !p.is_empty()) {
        evidence.push((EvLabel::Platform, p.to_owned()));
    }
    // `agent_warning` returns None for both "new enough" and "cannot parse", so parse first.
    if super::preflight::ToolVersion::parse(version).is_none() {
        return finding(
            Check::AgentVersion,
            Status::Unknown,
            MsgCode::AgentUnknown,
            Some(MsgCode::AgentUnknownWhy),
            evidence,
            Some(DocLink::SsmAgent),
        );
    }
    let (status, message) = if agent_warning(version, TunnelMode::Port).is_some() {
        (Status::Problem, MsgCode::AgentProblemBoth)
    } else if agent_warning(version, TunnelMode::RemoteHost).is_some() {
        (Status::Problem, MsgCode::AgentProblemRemoteHost)
    } else {
        (Status::Clear, MsgCode::AgentClear)
    };
    let link = (status == Status::Problem).then_some(DocLink::SsmAgent);
    finding(Check::AgentVersion, status, message, None, evidence, link)
}

fn instance_profile(ev: &NodeEvidence, ssm_denied: bool) -> Finding {
    let have_ec2 = ev.ec2_state.is_some();
    match (&ev.instance_profile, have_ec2 && !ssm_denied) {
        (None, true) => finding(
            Check::InstanceProfile,
            Status::Problem,
            MsgCode::ProfileProblem,
            None,
            Vec::new(),
            Some(DocLink::InstanceProfile),
        ),
        (Some(name), _) if have_ec2 => finding(
            Check::InstanceProfile,
            Status::Unknown,
            MsgCode::ProfileUnknownAttached,
            Some(MsgCode::ProfileUnknownAttachedWhy),
            vec![(EvLabel::InstanceProfile, name.clone())],
            Some(DocLink::InstanceProfile),
        ),
        _ => finding(
            Check::InstanceProfile,
            Status::Unknown,
            MsgCode::ProfileUnknownNoData,
            Some(MsgCode::ProfileUnknownNoDataWhy),
            Vec::new(),
            Some(DocLink::InstanceProfile),
        ),
    }
}
