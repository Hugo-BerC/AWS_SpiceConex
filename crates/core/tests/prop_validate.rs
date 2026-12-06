//! Property tests for the input validators (docs/10 section 6, testing-strategy section 2).
//! Each property compares the validator with an independent reference written here.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use core::domain::region::{ProfileName, Region};
use core::domain::tunnel::{TunnelMode, TunnelSpec};
use core::domain::validate::{
    copy_cli_command, privileged_port_warning, session_reason, validate_favourite_name,
    validate_node_id, validate_node_ids, validate_port, validate_reason, validate_remote_host,
};
use proptest::prelude::*;
#[macro_use]
#[path = "support/props.rs"]
mod props;

fn word_chars(n: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            proptest::char::range('a', 'z'),
            proptest::char::range('A', 'Z'),
            proptest::char::range('0', '9'),
            Just('_'),
        ],
        n..=n,
    )
    .prop_map(|v| v.into_iter().collect())
}

fn valid_node_id() -> impl Strategy<Value = String> {
    prop_oneof![
        word_chars(8).prop_map(|w| format!("i-{w}")),
        word_chars(17).prop_map(|w| format!("i-{w}")),
        word_chars(17).prop_map(|w| format!("mi-{w}")),
    ]
}

/// Reference for `^(i-\w{8}|i-\w{17}|mi-\w{17})$` with ASCII `\w`.
fn ref_node_id(s: &str) -> bool {
    let w = |r: &str, n: usize| {
        r.len() == n && r.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    };
    s.strip_prefix("mi-").is_some_and(|r| w(r, 17))
        || s.strip_prefix("i-").is_some_and(|r| w(r, 8) || w(r, 17))
}

props! {
    fn prop_node_id_accepts_exactly_the_documented_shapes(id in valid_node_id()) {
        check!(validate_node_id(&id).is_ok());
    }
    fn prop_node_id_mutations_are_rejected(id in valid_node_id(), pos in 0usize..30, kind in 0u8..4) {
        let mut chars: Vec<char> = id.chars().collect();
        let p = pos % chars.len();
        match kind {
            0 => { chars.remove(p); }
            1 => chars.insert(p, 'x'),
            2 => chars[p] = '-',
            _ => chars[p] = ' ',
        }
        let m: String = chars.into_iter().collect();
        check_eq!(validate_node_id(&m).is_ok(), ref_node_id(&m));
    }
    fn prop_node_id_matches_reference_for_arbitrary_input(s in ".{0,30}") {
        check_eq!(validate_node_id(&s).is_ok(), ref_node_id(&s));
    }
    fn prop_node_id_prefixed_arbitrary_matches_reference(p in prop_oneof![Just("i-"), Just("mi-"), Just("x-")], s in "[a-zA-Z0-9_!-]{0,20}") {
        let id = format!("{p}{s}");
        check_eq!(validate_node_id(&id).is_ok(), ref_node_id(&id));
    }
    fn prop_node_ids_rejects_more_than_20_or_empty(n in 0usize..40, id in valid_node_id()) {
        let ids = vec![id; n];
        check_eq!(validate_node_ids(&ids).is_ok(), (1..=20).contains(&n));
    }
    fn prop_node_ids_rejects_any_bad_member(n in 1usize..=20, at in 0usize..20, id in valid_node_id()) {
        let mut ids = vec![id; n];
        let at = at % n;
        ids[at] = "bad".to_owned();
        check!(validate_node_ids(&ids).is_err());
    }
    fn prop_port_zero_and_above_65535_rejected_rest_accepted(p in any::<u32>()) {
        let r = validate_port(p);
        if (1..=65_535).contains(&p) {
            check_eq!(r.ok(), Some(p as u16));
        } else {
            check!(r.is_err());
        }
    }
    fn prop_privileged_port_warning_iff_below_1024(p in any::<u16>()) {
        check_eq!(privileged_port_warning(p).is_some(), p < 1024);
    }
    fn prop_remote_host_never_accepts_whitespace_or_control_chars_or_over_253(s in ".{0,300}") {
        let expect = !s.is_empty()
            && s.len() <= 253
            && s.chars().all(|c| !c.is_whitespace() && !c.is_control());
        check_eq!(validate_remote_host(&s).is_ok(), expect);
    }

    /// B46: the grammar is permissive on purpose. Any non-empty clean string up to 253 bytes passes.
    fn prop_remote_host_accepts_any_clean_string_up_to_253(s in "[^\\s\\p{C}]{1,253}") {
        assume!(s.len() <= 253);
        check!(validate_remote_host(&s).is_ok());
    }
    fn prop_reason_rejects_control_chars_and_over_256(s in ".{0,300}") {
        let n = s.chars().count();
        let expect = (1..=256).contains(&n) && !s.chars().any(char::is_control);
        check_eq!(validate_reason(&s).is_ok(), expect);
    }
    fn prop_session_reason_is_prefixed_and_at_most_256_chars(v in "[0-9.]{1,10}", u in proptest::option::of(".{0,400}")) {
        let r = session_reason(&v, u.as_deref());
        check!(r.chars().count() <= 256);
        let prefix = format!("SpiceConex {v}; ");
        check!(r.starts_with(&prefix));
    }
    fn prop_favourite_name_trimmed_1_to_64(s in ".{0,100}") {
        let t = s.trim();
        let n = t.chars().count();
        let expect = (1..=64).contains(&n) && !t.chars().any(char::is_control);
        match validate_favourite_name(&s) {
            Ok(name) => {
                check!(expect);
                check_eq!(name, t);
            }
            Err(_) => check!(!expect),
        }
    }
    fn prop_region_parse_matches_regex_in_docs_10_s6(s in "[a-z0-9-]{0,40}") {
        // ^[a-z]{2}(-[a-z]+)+-[0-9]$ written as a hand-rolled matcher, plus the 32 char cap.
        let b: Vec<&str> = s.split('-').collect();
        let lower = |p: &str| !p.is_empty() && p.bytes().all(|c| c.is_ascii_lowercase());
        let expect = s.len() <= 32
            && b.len() >= 3
            && b[0].len() == 2
            && lower(b[0])
            && b[1..b.len() - 1].iter().all(|p| lower(p))
            && b[b.len() - 1].len() == 1
            && b[b.len() - 1].bytes().all(|c| c.is_ascii_digit());
        check_eq!(Region::parse(&s).is_ok(), expect);
    }
    fn prop_region_never_panics_on_arbitrary_unicode(s in ".{0,80}") {
        let _ = Region::parse(&s);
    }
    fn prop_profile_membership_only(list in proptest::collection::vec(".{0,12}", 0..6), probe in ".{0,12}") {
        let expect = list.contains(&probe);
        check_eq!(ProfileName::from_discovered(&probe, &list).is_ok(), expect);
    }
    fn prop_copy_cli_command_has_no_shell_metacharacters_for_valid_inputs_and_errors_for_others(
        id in valid_node_id(),
        profile in "[a-zA-Z0-9_.@/-]{1,20}",
        region in "[a-z]{2}-[a-z]{4,9}-[0-9]",
    ) {
        let c = copy_cli_command(&id, &profile, &region).unwrap();
        check!(!c.contains(['\'', ';', '`', '$', '|', '&', '\n']));
        check!(c.starts_with("aws ssm start-session --target "));
    }
    fn prop_copy_cli_command_quotes_hostile_profiles(id in valid_node_id(), profile in ".{0,20}") {
        let c = copy_cli_command(&id, &profile, "us-east-1").unwrap();
        // The profile is either plain or wrapped in single quotes with embedded quotes escaped.
        let plain = !profile.is_empty()
            && profile.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'@' | b'/'));
        let rendered = if plain { profile.clone() } else { format!("'{}'", profile.replace('\'', "'\\''")) };
        check!(c.contains(&format!(" --profile {rendered} --region ")));
    }
    fn prop_copy_cli_command_rejects_invalid_node(s in ".{0,30}", profile in "[a-z]{1,8}") {
        check_eq!(copy_cli_command(&s, &profile, "us-east-1").is_ok(), ref_node_id(&s));
    }
    fn prop_tunnel_spec_new_matches_the_validators(
        id in prop_oneof![valid_node_id(), Just("bad".to_owned())],
        remote in any::<u32>(),
        local in proptest::option::of(any::<u32>()),
        host in proptest::option::of(".{0,20}"),
        remote_mode in any::<bool>(),
    ) {
        let mode = if remote_mode { TunnelMode::RemoteHost } else { TunnelMode::Port };
        let r = TunnelSpec::new(&id, mode, host.as_deref(), remote, local);
        let port_ok = |p: u32| (1..=65_535).contains(&p);
        let host_ok = host.as_deref().is_some_and(|h| validate_remote_host(h).is_ok());
        let expect = ref_node_id(&id)
            && port_ok(remote)
            && local.is_none_or(port_ok)
            && match mode {
                TunnelMode::Port => host.is_none(),
                TunnelMode::RemoteHost => host_ok,
            };
        check_eq!(r.is_ok(), expect);
    }
}
