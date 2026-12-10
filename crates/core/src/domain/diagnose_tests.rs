#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::diagnose::{
    diagnose, Check, Diagnosis, DocLink, EvLabel, Headline, MsgCode, Status, NOT_CHECKED,
    NO_LAST_PING, PING_AFTER_LOAD,
};
use super::node::{NodeEvidence, NodeKind, ReadState, EC2_READ_ACTION, SSM_READ_ACTION};
use super::readiness::{NotReadyCause, PingStatus, Readiness};
use Check::*;
use Status::*;

const LOADED: i64 = 1_800_000_000;
const ID_I: &str = "i-0123456789abcdef0";
const ID_MI: &str = "mi-0123456789abcdef0";

/// Managed EC2 node, running, online, new agent.
fn managed() -> NodeEvidence {
    NodeEvidence {
        id: ID_I.to_owned(),
        kind: NodeKind::Ec2,
        readiness: Readiness::Ready,
        managed: true,
        ssm_read: ReadState::Read,
        ec2_read: ReadState::Read,
        ping: Some(PingStatus::Online),
        last_ping: Some(LOADED - 60),
        agent_version: Some("3.3.0.0".to_owned()),
        platform_type: Some("Linux".to_owned()),
        ec2_state: Some("running".to_owned()),
        state_reason: None,
        instance_profile: Some("prof".to_owned()),
        launch_time: Some(LOADED - 86_400),
    }
}

fn lost() -> NodeEvidence {
    NodeEvidence {
        readiness: Readiness::NotReady(NotReadyCause::ConnectionLost),
        ping: Some(PingStatus::ConnectionLost),
        last_ping: Some(LOADED - 3 * 3_600 - 12 * 60),
        ..managed()
    }
}

/// Running EC2 instance that SSM does not list.
fn unmanaged() -> NodeEvidence {
    NodeEvidence {
        readiness: Readiness::NotReady(NotReadyCause::NotManaged),
        managed: false,
        ping: None,
        last_ping: None,
        agent_version: None,
        platform_type: None,
        instance_profile: None,
        ..managed()
    }
}

/// SSM read denied: running EC2 row, readiness Unknown.
fn ssm_denied() -> NodeEvidence {
    NodeEvidence {
        readiness: Readiness::Unknown,
        ssm_read: ReadState::Denied(SSM_READ_ACTION),
        ..unmanaged()
    }
}

fn hybrid(ping: PingStatus) -> NodeEvidence {
    NodeEvidence {
        id: ID_MI.to_owned(),
        kind: NodeKind::Hybrid,
        readiness: Readiness::from_ping(ping),
        ping: Some(ping),
        ec2_read: ReadState::NotListed,
        ec2_state: None,
        instance_profile: None,
        launch_time: None,
        ..managed()
    }
}

fn shape(d: &Diagnosis) -> Vec<(Check, Status)> {
    d.findings.iter().map(|f| (f.check, f.status)).collect()
}

fn has_ev(d: &Diagnosis, check: Check, label: EvLabel) -> bool {
    d.findings
        .iter()
        .any(|f| f.check == check && f.evidence.iter().any(|(l, _)| *l == label))
}

fn with_agent(v: Option<&str>) -> NodeEvidence {
    NodeEvidence {
        agent_version: v.map(str::to_owned),
        ..managed()
    }
}

struct Row {
    name: &'static str,
    input: NodeEvidence,
    expect: Vec<(Check, Status)>,
}

fn row(name: &'static str, input: NodeEvidence, expect: &[(Check, Status)]) -> Row {
    Row {
        name,
        input,
        expect: expect.to_vec(),
    }
}

fn table() -> Vec<Row> {
    let ready = [
        (SsmRead, Clear),
        (ManagedListing, Clear),
        (Ec2State, Clear),
        (Ping, Clear),
        (AgentVersion, Clear),
        (StartPermission, Unknown),
    ];
    let with = |ping: Status, agent: Status, ec2: Status| {
        vec![
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ec2State, ec2),
            (Ping, ping),
            (AgentVersion, agent),
            (StartPermission, Unknown),
        ]
    };
    let stopped = |ping: Option<PingStatus>| NodeEvidence {
        ec2_state: Some("stopped".to_owned()),
        state_reason: Some("User initiated".to_owned()),
        ping,
        ..lost()
    };
    let unmanaged_shape = |profile: Status| {
        vec![
            (SsmRead, Clear),
            (ManagedListing, Problem),
            (Ec2State, Clear),
            (InstanceProfile, profile),
            (StartPermission, Unknown),
        ]
    };
    let denied_shape = |profile: Status| {
        vec![
            (SsmRead, Unknown),
            (ManagedListing, Unknown),
            (Ec2State, Clear),
            (InstanceProfile, profile),
            (StartPermission, Unknown),
        ]
    };
    let hybrid_shape = |ping: Status, agent: Status| {
        vec![
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ping, ping),
            (AgentVersion, agent),
            (HybridScope, Note),
            (StartPermission, Unknown),
        ]
    };
    let no_ec2 = |base: NodeEvidence, read| NodeEvidence {
        ec2_state: None,
        state_reason: None,
        instance_profile: None,
        launch_time: None,
        ec2_read: read,
        ..base
    };
    vec![
        row("managed ready", managed(), &ready),
        row(
            "managed ready, no agent",
            with_agent(None),
            &with(Clear, Unknown, Clear),
        ),
        row("connection lost", lost(), &with(Problem, Clear, Clear)),
        row(
            "connection lost, no last ping",
            NodeEvidence {
                last_ping: None,
                ..lost()
            },
            &with(Problem, Clear, Clear),
        ),
        row(
            "inactive",
            NodeEvidence {
                readiness: Readiness::NotReady(NotReadyCause::Inactive),
                ping: Some(PingStatus::Inactive),
                ..managed()
            },
            &with(Unknown, Clear, Clear),
        ),
        row(
            "stopped and lost",
            stopped(Some(PingStatus::ConnectionLost)),
            &with(Problem, Clear, Problem),
        ),
        row(
            "stopped, still online",
            NodeEvidence {
                readiness: Readiness::Ready,
                ..stopped(Some(PingStatus::Online))
            },
            &with(Clear, Clear, Problem),
        ),
        row(
            "terminated",
            NodeEvidence {
                ec2_state: Some("terminated".to_owned()),
                ..lost()
            },
            &with(Problem, Clear, Problem),
        ),
        row(
            "pending",
            NodeEvidence {
                ec2_state: Some("pending".to_owned()),
                ..lost()
            },
            &with(Problem, Clear, Problem),
        ),
        row(
            "shutting-down",
            NodeEvidence {
                ec2_state: Some("shutting-down".to_owned()),
                ..lost()
            },
            &with(Problem, Clear, Problem),
        ),
        row(
            "managed, ec2 denied",
            no_ec2(lost(), ReadState::Denied(EC2_READ_ACTION)),
            &with(Problem, Clear, Unknown),
        ),
        row(
            "managed, ec2 not returned",
            no_ec2(managed(), ReadState::NotListed),
            &with(Clear, Clear, Unknown),
        ),
        row(
            "agent 2.9.0.0",
            with_agent(Some("2.9.0.0")),
            &with(Clear, Problem, Clear),
        ),
        row(
            "agent 3.0.221.0",
            with_agent(Some("3.0.221.0")),
            &with(Clear, Problem, Clear),
        ),
        row(
            "agent 3.0.222.0",
            with_agent(Some("3.0.222.0")),
            &with(Clear, Problem, Clear),
        ),
        row(
            "agent 3.1.1373.0",
            with_agent(Some("3.1.1373.0")),
            &with(Clear, Problem, Clear),
        ),
        row(
            "agent 3.1.1374.0",
            with_agent(Some("3.1.1374.0")),
            &with(Clear, Clear, Clear),
        ),
        row(
            "agent unknown text",
            with_agent(Some("unknown")),
            &with(Clear, Unknown, Clear),
        ),
        row(
            "agent empty",
            with_agent(Some("")),
            &with(Clear, Unknown, Clear),
        ),
        row(
            "agent 100 chars",
            with_agent(Some(&"9".repeat(100))),
            &with(Clear, Unknown, Clear),
        ),
        row(
            "unmanaged, no profile",
            unmanaged(),
            &unmanaged_shape(Problem),
        ),
        row(
            "unmanaged, profile attached",
            NodeEvidence {
                instance_profile: Some("role-x".to_owned()),
                ..unmanaged()
            },
            &unmanaged_shape(Unknown),
        ),
        row(
            "unmanaged, no ec2 data",
            no_ec2(unmanaged(), ReadState::NotListed),
            &[
                (SsmRead, Clear),
                (ManagedListing, Problem),
                (Ec2State, Unknown),
                (InstanceProfile, Unknown),
                (StartPermission, Unknown),
            ],
        ),
        row(
            "ssm denied, no profile",
            ssm_denied(),
            &denied_shape(Unknown),
        ),
        row(
            "ssm denied, profile attached",
            NodeEvidence {
                instance_profile: Some("role-x".to_owned()),
                ..ssm_denied()
            },
            &denied_shape(Unknown),
        ),
        row(
            "hybrid online",
            hybrid(PingStatus::Online),
            &hybrid_shape(Clear, Clear),
        ),
        row(
            "hybrid lost",
            hybrid(PingStatus::ConnectionLost),
            &hybrid_shape(Problem, Clear),
        ),
        row(
            "hybrid inactive",
            hybrid(PingStatus::Inactive),
            &hybrid_shape(Unknown, Clear),
        ),
        row(
            "hybrid old agent",
            NodeEvidence {
                agent_version: Some("2.3.0.0".to_owned()),
                ..hybrid(PingStatus::Online)
            },
            &hybrid_shape(Clear, Problem),
        ),
        row(
            "hybrid no agent",
            NodeEvidence {
                agent_version: None,
                ..hybrid(PingStatus::Online)
            },
            &hybrid_shape(Clear, Unknown),
        ),
        row(
            "hybrid lost, no last ping",
            NodeEvidence {
                last_ping: None,
                ..hybrid(PingStatus::ConnectionLost)
            },
            &hybrid_shape(Problem, Clear),
        ),
    ]
}

#[test]
fn decision_table_has_at_least_30_rows_and_each_matches() {
    let rows = table();
    assert!(rows.len() >= 30, "only {} rows", rows.len());
    for r in &rows {
        let d = diagnose(&r.input, LOADED);
        assert_eq!(shape(&d), r.expect, "row: {}", r.name);
        assert_eq!(d.node_id, r.input.id, "row: {}", r.name);
        assert_eq!(d.not_checked, NOT_CHECKED, "row: {}", r.name);
    }
}

#[test]
fn check_order_is_fixed_for_five_nodes() {
    for ev in [
        managed(),
        lost(),
        unmanaged(),
        ssm_denied(),
        hybrid(PingStatus::Online),
    ] {
        let d = diagnose(&ev, LOADED);
        let checks: Vec<Check> = d.findings.iter().map(|f| f.check).collect();
        let mut sorted = checks.clone();
        sorted.sort();
        assert_eq!(checks, sorted);
        let mut all = Check::ALL.to_vec();
        all.retain(|c| checks.contains(c));
        assert_eq!(checks, all);
        assert_eq!(checks.first(), Some(&SsmRead));
        assert_eq!(checks.last(), Some(&StartPermission));
    }
}

#[test]
fn agent_boundaries_pin_the_messages() {
    let msg = |v: &str| {
        let d = diagnose(&with_agent(Some(v)), LOADED);
        d.findings
            .iter()
            .find(|f| f.check == AgentVersion)
            .unwrap()
            .message
    };
    assert_eq!(msg("3.0.221.0"), MsgCode::AgentProblemBoth);
    assert_eq!(msg("3.0.222.0"), MsgCode::AgentProblemRemoteHost);
    assert_eq!(msg("3.1.1373.0"), MsgCode::AgentProblemRemoteHost);
    assert_eq!(msg("3.1.1374.0"), MsgCode::AgentClear);
    assert_eq!(msg("unknown"), MsgCode::AgentUnknown);
    assert_eq!(msg(""), MsgCode::AgentUnknown);
    assert_eq!(msg(&"9".repeat(100)), MsgCode::AgentUnknown);
}

#[test]
fn agent_version_evidence_is_cut_at_40_characters() {
    let d = diagnose(&with_agent(Some(&"9.".repeat(100))), LOADED);
    let f = d.findings.iter().find(|f| f.check == AgentVersion).unwrap();
    let v = &f
        .evidence
        .iter()
        .find(|(l, _)| *l == EvLabel::AgentVersion)
        .unwrap()
        .1;
    assert_eq!(v.chars().count(), 40);
}

#[test]
fn ec2_state_evidence() {
    let d = diagnose(
        &NodeEvidence {
            ec2_state: Some("stopped".to_owned()),
            state_reason: Some("User initiated (2026-01-01)".to_owned()),
            ..lost()
        },
        LOADED,
    );
    assert!(has_ev(&d, Ec2State, EvLabel::InstanceState));
    assert!(has_ev(&d, Ec2State, EvLabel::StateReason));
    assert!(has_ev(&d, Ec2State, EvLabel::PingStatus));
    let d = diagnose(&no_ec2_denied(), LOADED);
    assert!(has_ev(&d, Ec2State, EvLabel::DeniedAction));
}

fn no_ec2_denied() -> NodeEvidence {
    NodeEvidence {
        ec2_state: None,
        ec2_read: ReadState::Denied(EC2_READ_ACTION),
        ..managed()
    }
}

#[test]
fn hybrid_has_no_ec2_state_finding() {
    let d = diagnose(&hybrid(PingStatus::Online), LOADED);
    assert!(d.findings.iter().all(|f| f.check != Ec2State));
    assert!(d.findings.iter().all(|f| f.check != InstanceProfile));
}

#[test]
fn ping_has_no_threshold() {
    for age in [1, 400 * 86_400] {
        let d = diagnose(
            &NodeEvidence {
                last_ping: Some(LOADED - age),
                ..lost()
            },
            LOADED,
        );
        assert_eq!(shape(&d)[3], (Ping, Problem));
    }
}

#[test]
fn ping_evidence_and_age_text() {
    let d = diagnose(&lost(), LOADED);
    let f = d.findings.iter().find(|f| f.check == Ping).unwrap();
    let age = &f
        .evidence
        .iter()
        .find(|(l, _)| *l == EvLabel::LastPingAge)
        .unwrap()
        .1;
    assert_eq!(age, "3 h 12 min");
    let d = diagnose(
        &NodeEvidence {
            last_ping: Some(LOADED - 3 * 86_400 - 3_600),
            ..lost()
        },
        LOADED,
    );
    let f = d.findings.iter().find(|f| f.check == Ping).unwrap();
    assert!(f.evidence.iter().any(|(_, v)| v == "3 d 1 h 0 min"));
    let d = diagnose(
        &NodeEvidence {
            last_ping: None,
            ..lost()
        },
        LOADED,
    );
    let f = d.findings.iter().find(|f| f.check == Ping).unwrap();
    assert!(f.evidence.iter().any(|(_, v)| v == NO_LAST_PING));
    let d = diagnose(
        &NodeEvidence {
            last_ping: Some(LOADED + 500),
            ..lost()
        },
        LOADED,
    );
    let f = d.findings.iter().find(|f| f.check == Ping).unwrap();
    assert_eq!(f.status, Problem);
    assert!(f.evidence.iter().any(|(_, v)| v == PING_AFTER_LOAD));
}

#[test]
fn text_depends_on_loaded_at_not_on_wall_clock() {
    let a = diagnose(&lost(), LOADED);
    let b = diagnose(&lost(), LOADED);
    assert_eq!(a, b);
    // Moving `loaded_at` (not the wall clock) moves the age.
    let later = diagnose(&lost(), LOADED + 3_600);
    assert_ne!(a.findings[3].evidence, later.findings[3].evidence);
}

#[test]
fn ssm_denied_names_the_action_and_starts_the_list() {
    let d = diagnose(&ssm_denied(), LOADED);
    assert_eq!(d.findings[0].check, SsmRead);
    assert_eq!(d.findings[0].status, Unknown);
    assert!(d.findings[0]
        .evidence
        .iter()
        .any(|(l, v)| *l == EvLabel::DeniedAction && v == SSM_READ_ACTION));
    assert!(MsgCode::SsmReadUnknown
        .text()
        .contains("ssm:DescribeInstanceInformation"));
    assert!(MsgCode::SsmReadUnknown
        .text()
        .contains("Connecting stays possible"));
}

#[test]
fn start_permission_is_always_unknown() {
    for ev in [
        managed(),
        lost(),
        unmanaged(),
        ssm_denied(),
        hybrid(PingStatus::Online),
        hybrid(PingStatus::Inactive),
    ] {
        let d = diagnose(&ev, LOADED);
        let f = d.findings.last().unwrap();
        assert_eq!((f.check, f.status), (StartPermission, Unknown));
        assert_eq!(
            d.findings
                .iter()
                .filter(|f| f.check == StartPermission)
                .count(),
            1
        );
    }
}

#[test]
fn headlines() {
    assert_eq!(diagnose(&managed(), LOADED).headline, Headline::NodeIsReady);
    // A Ready node still gets findings.
    assert_eq!(diagnose(&managed(), LOADED).findings.len(), 6);
    assert_eq!(
        diagnose(&lost(), LOADED).headline,
        Headline::ProblemsFound(1)
    );
    let two = NodeEvidence {
        ec2_state: Some("stopped".to_owned()),
        ..lost()
    };
    assert_eq!(diagnose(&two, LOADED).headline, Headline::ProblemsFound(2));
    assert_eq!(
        diagnose(&unmanaged(), LOADED).headline,
        Headline::ProblemsFound(2)
    );
    assert_eq!(
        diagnose(&ssm_denied(), LOADED).headline,
        Headline::NothingFoundInLoadedData
    );
    let inactive = NodeEvidence {
        readiness: Readiness::NotReady(NotReadyCause::Inactive),
        ping: Some(PingStatus::Inactive),
        ..managed()
    };
    let h = diagnose(&inactive, LOADED).headline;
    assert_eq!(h, Headline::NothingFoundInLoadedData);
    assert!(h
        .message()
        .text()
        .contains("does not mean the node is reachable"));
}

#[test]
fn problems_count_matches_findings() {
    for r in table() {
        let d = diagnose(&r.input, LOADED);
        let n = d.findings.iter().filter(|f| f.status == Problem).count();
        match d.headline {
            Headline::NodeIsReady => assert_eq!(r.input.readiness, Readiness::Ready, "{}", r.name),
            Headline::ProblemsFound(k) => assert!(k == n && n > 0, "{}", r.name),
            Headline::NothingFoundInLoadedData => assert_eq!(n, 0, "{}", r.name),
        }
    }
}

#[test]
fn every_unknown_finding_says_why() {
    for r in table() {
        for f in diagnose(&r.input, LOADED).findings {
            match f.status {
                Unknown => {
                    let why = f
                        .why_unknown
                        .unwrap_or_else(|| panic!("{}: {:?}", r.name, f.check));
                    assert!(!why.text().is_empty());
                }
                _ => assert!(f.why_unknown.is_none(), "{}: {:?}", r.name, f.check),
            }
        }
    }
}

#[test]
fn not_checked_list_is_pinned() {
    let texts: Vec<&str> = NOT_CHECKED.iter().map(|m| m.text()).collect();
    assert_eq!(
        texts,
        [
            "security groups and network ACLs",
            "route tables and NAT",
            "VPC endpoints for ssm, ssmmessages and ec2messages",
            "DNS",
            "contents of the instance profile role",
            "Default Host Management Configuration",
            "whether the caller may start sessions",
        ]
    );
}

#[test]
fn message_table_wording_scan() {
    let mut codes = std::collections::HashSet::new();
    for m in MsgCode::ALL {
        assert!(codes.insert(m.code()), "duplicate code {}", m.code());
        let t = m.text().to_lowercase();
        for banned in [
            "because",
            "caused by",
            "the cause is",
            "the reason is",
            "healthy",
            "root cause",
        ] {
            assert!(!t.contains(banned), "{} contains {banned}", m.code());
        }
        if t.contains("reachable") {
            assert!(
                t.contains("does not mean the node is reachable")
                    || t.contains("not being reachable"),
                "bare 'reachable' in {}",
                m.code()
            );
        }
        for bare in [" ok ", " ok.", "all good"] {
            assert!(!t.contains(bare), "{} contains {bare}", m.code());
        }
        assert!(!t.is_empty());
    }
}

#[test]
fn problem_messages_use_the_consistent_with_form() {
    for r in table() {
        for f in diagnose(&r.input, LOADED).findings {
            if f.status == Problem {
                assert!(
                    f.message.text().starts_with("Consistent with: "),
                    "{}",
                    f.message.code()
                );
            }
        }
    }
}

#[test]
fn links_are_the_closed_docs_list() {
    for l in DocLink::ALL {
        assert!(l.url().starts_with("https://docs.aws.amazon.com/"));
    }
    let urls: std::collections::HashSet<_> = DocLink::ALL.iter().map(|l| l.url()).collect();
    assert_eq!(urls.len(), 4);
    // Prerequisite messages carry a link.
    for ev in [
        unmanaged(),
        ssm_denied(),
        lost(),
        with_agent(Some("2.9.0.0")),
    ] {
        let d = diagnose(&ev, LOADED);
        for f in &d.findings {
            if matches!(
                f.message,
                MsgCode::ManagedProblem
                    | MsgCode::ProfileProblem
                    | MsgCode::AgentProblemBoth
                    | MsgCode::PingProblem
            ) {
                assert!(f.link.is_some(), "{}", f.message.code());
            }
        }
    }
}

#[test]
fn profile_evidence_is_the_name_only() {
    let ev = NodeEvidence {
        instance_profile: Some("role-x".to_owned()),
        ..unmanaged()
    };
    let d = diagnose(&ev, LOADED);
    let f = d
        .findings
        .iter()
        .find(|f| f.check == InstanceProfile)
        .unwrap();
    assert_eq!(
        f.evidence,
        vec![(EvLabel::InstanceProfile, "role-x".to_owned())]
    );
}

mod prop {
    use super::*;
    use proptest::prelude::*;

    fn text() -> impl Strategy<Value = Option<String>> {
        prop_oneof![
            Just(None),
            Just(Some(String::new())),
            "\\PC{0,40}".prop_map(Some),
            "[\\x00-\\x1f]{1,10}".prop_map(Some),
            Just(Some("x".repeat(10_000))),
        ]
    }

    fn read() -> impl Strategy<Value = ReadState> {
        prop_oneof![
            Just(ReadState::Read),
            Just(ReadState::NotListed),
            Just(ReadState::Denied(SSM_READ_ACTION)),
            Just(ReadState::Denied(EC2_READ_ACTION)),
        ]
    }

    fn evidence() -> impl Strategy<Value = NodeEvidence> {
        let ping = prop_oneof![
            Just(None),
            Just(Some(PingStatus::Online)),
            Just(Some(PingStatus::ConnectionLost)),
            Just(Some(PingStatus::Inactive)),
        ];
        let readiness = prop_oneof![
            Just(Readiness::Ready),
            Just(Readiness::Unknown),
            Just(Readiness::NotReady(NotReadyCause::ConnectionLost)),
            Just(Readiness::NotReady(NotReadyCause::Inactive)),
            Just(Readiness::NotReady(NotReadyCause::NotManaged)),
        ];
        let time = prop_oneof![Just(None), any::<i64>().prop_map(Some)];
        (
            (text(), any::<bool>(), any::<bool>(), readiness),
            (read(), read(), ping, time.clone(), time),
            (text(), text(), text(), text(), text()),
        )
            .prop_map(|(a, b, c)| NodeEvidence {
                id: a.0.unwrap_or_default(),
                kind: if a.1 { NodeKind::Hybrid } else { NodeKind::Ec2 },
                managed: a.2,
                readiness: a.3,
                ssm_read: b.0,
                ec2_read: b.1,
                ping: b.2,
                last_ping: b.3,
                launch_time: b.4,
                agent_version: c.0,
                platform_type: c.1,
                ec2_state: c.2,
                state_reason: c.3,
                instance_profile: c.4,
            })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]
        #[test]
        fn diagnose_never_panics_and_keeps_order(ev in evidence(), at in any::<i64>()) {
            let d = diagnose(&ev, at);
            let checks: Vec<Check> = d.findings.iter().map(|f| f.check).collect();
            let mut sorted = checks.clone();
            sorted.sort();
            prop_assert_eq!(&checks, &sorted);
            prop_assert_eq!(checks.first(), Some(&SsmRead));
            prop_assert_eq!(checks.last(), Some(&StartPermission));
            for f in &d.findings {
                prop_assert!(MsgCode::ALL.contains(&f.message));
                if let Some(w) = f.why_unknown {
                    prop_assert!(MsgCode::ALL.contains(&w));
                }
            }
            prop_assert!(MsgCode::ALL.contains(&d.headline.message()));
        }
    }
}
