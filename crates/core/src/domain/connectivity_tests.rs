//! Tests of the connectivity preset domain (spec connectivity-preset, criteria 1.x, 2.x, 4.x, 7.2).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::connectivity::*;
use proptest::prelude::*;

/// A generator of valid host names: 1 to 4 labels that start and end with a letter, digit or _.
const HOST_RE: &str =
    "[A-Za-z0-9_]([A-Za-z0-9_-]{0,8}[A-Za-z0-9_])?(\\.[A-Za-z0-9_]([A-Za-z0-9_-]{0,8}[A-Za-z0-9_])?){0,3}";

fn rows(v: &[(&str, u16)]) -> Vec<(String, u16)> {
    v.iter().map(|(h, p)| ((*h).to_owned(), *p)).collect()
}

fn parse(n: usize, out: &str) -> ParsedConnectivity {
    parse_connectivity_output(n, out)
}

fn kinds(p: &ParsedConnectivity) -> Vec<ConnectivityKind> {
    p.results.iter().map(|r| r.kind).collect()
}

/// Forty-plus hostile hosts: each metacharacter alone and inside a valid name, whitespace,
/// controls, non-ASCII, leading dash or dot, length 0 and 254.
fn hostile_hosts() -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for c in [
        ';', '|', '&', '$', '`', '(', ')', '<', '>', '\\', '\'', '"', '*', '?', '[', ']', '{', '}',
        '!', '#', '~', '%', '=', ',', '/', ' ',
    ] {
        v.push(c.to_string());
        v.push(format!("db{c}internal"));
    }
    for s in [
        "",
        "a\tb",
        "a\nb",
        "a\rb",
        "a\0b",
        "é.example",
        "db.\u{ff11}\u{ff12}",
        "db\u{200f}.example",
        "\u{202e}moc.elpmaxe",
        "-e",
        "--help",
        ".hidden",
        "; id",
        "$(id)",
        "`id`",
        "|| true",
        "&& id",
        "x\nid",
        "${IFS}",
        "-e /bin/sh",
        "%s",
        "../../etc/passwd",
        "fe80::1%eth0",
        "1:2",
        ":",
        "g::1",
        ":::::",
        "1::2::3",
        "12345::1",
        "::1::",
        "a..b",
        "a.",
        "a-",
        "a.-b",
        "a-.b",
        ".",
        "..",
    ] {
        v.push(s.to_owned());
    }
    v.push("a".repeat(254));
    v
}

// ------------------------------------------------------------------ 1.x

#[test]
fn host_accepts_names_ipv4_and_ipv6_examples() {
    let long = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(61)
    );
    assert_eq!(long.len(), 253);
    for h in [
        "db.internal.example",
        "10.0.0.5",
        "localhost",
        "a",
        long.as_str(),
        "2001:db8::1",
        "::1",
        "::ffff:192.0.2.1",
        "host_1",
        "xn--bcher-kva.example",
        "_dmarc.example",
        "A-B.c",
        "a.b-c.d",
        "1.2.3.4",
        "fe80::1",
        "2001:0db8:0000:0000:0000:0000:0000:0001",
    ] {
        assert!(ConnectivityHost::new(h).is_ok(), "{h}");
    }
}

#[test]
fn host_rejects_forty_hostile_strings() {
    let bad = hostile_hosts();
    assert!(bad.len() >= 40, "{}", bad.len());
    for h in &bad {
        assert!(ConnectivityHost::new(h).is_err(), "accepted {h:?}");
    }
}

#[test]
fn constructor_rejects_hostile_hosts_without_boundary() {
    for h in hostile_hosts() {
        let r = ConnectivityRows::new(&[(h.clone(), 80)]);
        assert!(r.is_err(), "accepted {h:?}");
        // The error names the row and the rule, never the text.
        let e = r.unwrap_err();
        assert!(e.user_message.contains("Row 1"), "{}", e.user_message);
        assert!(h.is_empty() || !e.user_message.contains(&h) || h.len() < 3);
    }
}

proptest! {
    #[test]
    fn prop_host_accepted_only_if_all_chars_allowed(s in "\\PC{0,40}") {
        if is_valid_host(&s) {
            prop_assert!(!s.is_empty() && s.len() <= 253 && s.is_ascii());
            prop_assert!(s.chars().all(|c| c.is_ascii_alphanumeric() || "_.-:".contains(c)));
            prop_assert!(!s.starts_with('-') && !s.starts_with('.'));
        }
    }
    #[test]
    fn prop_ascii_noise_never_accepted_with_metacharacter(
        a in "[A-Za-z0-9]{1,10}", m in "[;|&$`()<>\\\\'\"*?\\[\\]{}!#~%=,/ \\t\\n]", b in "[A-Za-z0-9]{0,10}"
    ) {
        let h = format!("{a}{m}{b}");
        prop_assert!(!is_valid_host(&h));
    }
    #[test]
    fn prop_generated_good_hosts_are_accepted(h in HOST_RE) {
        prop_assert!(is_valid_host(&h));
    }
}

#[test]
fn port_bounds_1_and_65535() {
    assert!(ConnectivityPort::new(1).is_ok());
    assert!(ConnectivityPort::new(65535).is_ok());
    assert!(ConnectivityPort::new(0).is_err());
    for t in ["1", "80", "65535"] {
        assert!(is_valid_port_text(t), "{t}");
    }
    for t in ["", "0", "01", "65536", "-1", "1.5", "80 ", "٣", "123456"] {
        assert!(!is_valid_port_text(t), "{t:?}");
    }
}

proptest! {
    #[test]
    fn prop_port_text_matches_u16_rule(n in 0u32..200_000) {
        prop_assert_eq!(is_valid_port_text(&n.to_string()), (1..=65_535).contains(&n));
    }
}

#[test]
fn rows_count_bounds_1_to_20() {
    let one = rows(&[("a", 1)]);
    assert!(ConnectivityRows::new(&one).is_ok());
    assert!(ConnectivityRows::new(&[]).is_err());
    let twenty: Vec<_> = (0..20)
        .map(|i| (format!("h{i}"), 1000 + i as u16))
        .collect();
    assert_eq!(ConnectivityRows::new(&twenty).unwrap().len(), 20);
    let mut twenty_one = twenty;
    twenty_one.push(("x".to_owned(), 1));
    assert!(ConnectivityRows::new(&twenty_one).is_err());
}

#[test]
fn duplicate_rows_keep_index() {
    let r = ConnectivityRows::new(&rows(&[("a", 1), ("a", 1)])).unwrap();
    assert_eq!(r.len(), 2);
    let parsed = parse(2, "SCX1|TOOL|nc\nSCX1|1|REFUSED\n");
    assert_eq!(
        kinds(&parsed),
        [ConnectivityKind::NoResult, ConnectivityKind::Refused]
    );
}

// ------------------------------------------------------------------ 2.x

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn prop_encode_decode_round_trip_256(
        v in proptest::collection::vec((HOST_RE, 1u16..=65535), 1..=20)
    ) {
        let enc = encode_payload(v.iter().map(|(h, p)| (h.as_str(), *p)));
        prop_assert_eq!(decode_payload(&enc).unwrap(), v.clone());
        prop_assert!(enc.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')));
    }
    #[test]
    fn prop_base64_round_trips_any_bytes(b in proptest::collection::vec(any::<u8>(), 0..200)) {
        prop_assert_eq!(base64_decode(&base64_encode(&b)).unwrap(), b);
    }
}

#[test]
fn base64_matches_known_vectors_and_rejects_bad_text() {
    for (plain, enc) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
    ] {
        assert_eq!(base64_encode(plain.as_bytes()), enc);
        assert_eq!(base64_decode(enc).unwrap(), plain.as_bytes());
    }
    for bad in ["Zg", "Z===", "Zg=a", "Zm9v====", "Zm9v\n", "Zm 9v", "=Zm9"] {
        assert!(base64_decode(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn encoded_charset_and_max_length_6936() {
    let host = "a".repeat(253);
    let v: Vec<_> = (0..20).map(|_| (host.clone(), 65535u16)).collect();
    let r = ConnectivityRows::new(&v).unwrap();
    let enc = r.encoded();
    assert_eq!(enc.len(), MAX_ENCODED_LEN);
    assert!(r.command_text().is_ok());
}

#[test]
fn builder_errors_on_forced_bad_literal() {
    for bad in [
        "a'b",
        "a b",
        "a$b",
        "a`b",
        "a\\b",
        "a\nb",
        "QUJD'; id; '",
        "=QUJD",
        "QUJD===",
        &"A".repeat(MAX_ENCODED_LEN + 4),
    ] {
        assert!(build_command_from_encoded(bad).is_err(), "{bad:?}");
    }
    assert!(build_command_from_encoded("").is_ok());
    assert!(build_command_from_encoded("QUJD").is_ok());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]
    #[test]
    fn command_text_minus_data_line_equals_constant(
        v in proptest::collection::vec((HOST_RE, 1u16..=65535), 1..=20)
    ) {
        let r = ConnectivityRows::new(&v).unwrap();
        let text = r.command_text().unwrap();
        let (first, rest) = text.split_once('\n').unwrap();
        prop_assert_eq!(rest, script());
        prop_assert_eq!(first, format!("DATA='{}'", r.encoded()));
    }
}

#[test]
fn script_sha256_is_pinned() {
    assert_eq!(
        script_sha256(),
        SCRIPT_SHA256,
        "script changed: new version, new hash, review"
    );
}

#[test]
fn script_within_80_lines_8kib_and_run_command_limits_at_max_rows() {
    let s = script();
    assert!(s.lines().count() <= 80, "{}", s.lines().count());
    assert!(s.len() <= 8 * 1024, "{}", s.len());
    assert!(!s.contains('\r'));
    let host = "a".repeat(253);
    let v: Vec<_> = (0..20).map(|_| (host.clone(), 65535u16)).collect();
    let text = ConnectivityRows::new(&v).unwrap().command_text().unwrap();
    assert!(super::remote_exec::validate_commands(&text).is_ok());
}

#[test]
fn script_has_no_forbidden_tokens_and_only_allowed_redirections() {
    let s = script();
    for t in [
        "eval", "source", "`", "xargs", "curl", "wget", "ssh", "rm ", "sudo",
    ] {
        assert!(!s.contains(t), "forbidden token {t:?}");
    }
    // Every `bash -c` body is a single-quoted constant that reads only positional arguments.
    for line in s.lines().filter(|l| l.contains("bash -c")) {
        let after = line.split("bash -c ").nth(1).unwrap();
        assert!(after.starts_with('\''), "{line}");
        let body = &after[1..after[1..].find('\'').unwrap() + 1];
        assert_eq!(body, "exec 3<>\"/dev/tcp/$1/$2\"", "{line}");
    }
    // The data variable is never run as a command and never expanded outside quotes.
    for bad in ["$($DATA", "$(${DATA", "sh \"$DATA", "$DATA |"] {
        assert!(!s.contains(bad), "{bad}");
    }
    assert_eq!(
        s.matches("$DATA").count() + s.matches("\"$DATA\"").count(),
        2,
        "one use of DATA"
    );
    // Redirection targets: /dev/null, /dev/tcp with positional arguments, or a descriptor.
    for tok in s.split_whitespace() {
        let t = tok.trim_matches(|c| c == '\'' || c == '"' || c == ')' || c == '(');
        for op in [">", "<"] {
            if let Some(i) = t.find(op) {
                let target = t[i + op.len()..]
                    .trim_start_matches(['>', '<', '&'])
                    .trim_matches('"')
                    .trim_end_matches(';');
                let ok = target.is_empty()
                    || target == "/dev/null"
                    || target.starts_with("/dev/tcp/$1/$2")
                    || target.starts_with('&')
                    || target.chars().all(|c| c.is_ascii_digit())
                    || target.starts_with("3<>")
                    || target == "&1";
                assert!(ok, "redirection target {target:?} in {tok:?}");
            }
        }
    }
    assert!(
        !s.contains("/dev/tcp/127"),
        "the probe uses positional arguments too"
    );
}

#[test]
fn script_has_one_connect_limit_of_five_seconds() {
    let s = script();
    assert_eq!(CONNECT_SECONDS, 5);
    assert!(s.contains("-w 5 "));
    assert!(s.contains("timeout 5 "));
    for line in s.lines() {
        for opt in ["-w ", "timeout "] {
            let mut rest = line;
            while let Some(i) = rest.find(opt) {
                let tail = &rest[i + opt.len()..];
                let n: String = tail.chars().take_while(char::is_ascii_digit).collect();
                if !n.is_empty() {
                    assert_eq!(n, "5", "{line}");
                }
                rest = tail;
            }
        }
    }
}

/// Seeded injection attempts (2.7). Each is rejected, and, forced through the raw encoder, never
/// appears in the command text outside the base64 literal.
fn injection_attempts() -> Vec<String> {
    let mut v: Vec<String> = [
        "; id",
        "$(id)",
        "`id`",
        "|| true",
        "&& id",
        "a\nid",
        "\"",
        "'",
        "\\",
        "${IFS}",
        "--help",
        "-e /bin/sh",
        "%s",
        "../../etc/passwd",
        "é",
        "\u{202e}",
        "x;touch /tmp/pwn",
        "x$(touch /tmp/pwn)",
        "x`touch /tmp/pwn`",
        "x'; touch /tmp/pwn; '",
        "x\" ; touch /tmp/pwn ; \"",
        "x\ntouch /tmp/pwn",
        "x\r\ntouch /tmp/pwn",
        "x & touch /tmp/pwn",
        "x | sh",
        "x > /tmp/pwn",
        "x < /etc/passwd",
        "$HOME",
        "${HOME}",
        "$((1+1))",
        "a b",
        "a\tb",
        "日本語.example",
        "😀.example",
        "x\u{0}y",
        "*",
        "?",
        "[a-z]",
        "{a,b}",
        "~root",
        "!!",
        "#",
        "x=y",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    v.push("a".repeat(300));
    v
}

#[test]
fn injection_attempts_rejected_and_inert_in_command_text() {
    let attempts = injection_attempts();
    assert!(attempts.len() >= 30);
    for h in &attempts {
        assert!(
            ConnectivityRows::new(&[(h.clone(), 80)]).is_err(),
            "accepted {h:?}"
        );
        let enc = encode_payload([(h.as_str(), 80u16)]);
        let text = build_command_from_encoded(&enc).unwrap();
        let (data_line, rest) = text.split_once('\n').unwrap();
        assert_eq!(
            rest,
            script(),
            "text outside the data line changed for {h:?}"
        );
        assert_eq!(data_line, format!("DATA='{enc}'"));
        let lit = &data_line[6..data_line.len() - 1];
        assert!(!lit.contains(h.as_str()) || h.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(!text[data_line.len()..].contains("touch /tmp/pwn"));
    }
}

proptest! {
    #[test]
    fn prop_any_text_is_inert_in_command_text(h in "\\PC{1,60}", p in any::<u16>()) {
        let enc = encode_payload([(h.as_str(), p)]);
        let text = build_command_from_encoded(&enc).unwrap();
        let (data_line, rest) = text.split_once('\n').unwrap();
        prop_assert_eq!(rest, script());
        prop_assert!(data_line.starts_with("DATA='") && data_line.ends_with('\''));
        let lit = &data_line[6..data_line.len() - 1];
        prop_assert!(lit.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')));
        if !is_valid_host(&h) {
            prop_assert!(ConnectivityRows::new(&[(h.clone(), p.max(1))]).is_err());
        }
    }
}

// ------------------------------------------------------------------ 4.x

#[test]
fn parser_one_result_per_row_each_kind() {
    let out = "SCX1|TOOL|nc\nSCX1|0|OK\nSCX1|1|TIMEOUT\nSCX1|2|REFUSED\nSCX1|3|UNREACHABLE|dns\nSCX1|4|UNKNOWN|x7\n";
    let p = parse(6, out);
    assert_eq!(
        kinds(&p),
        [
            ConnectivityKind::Ok,
            ConnectivityKind::Timeout,
            ConnectivityKind::Refused,
            ConnectivityKind::Unreachable,
            ConnectivityKind::Unknown,
            ConnectivityKind::NoResult,
        ]
    );
    assert_eq!(p.results[3].detail.as_deref(), Some("dns"));
    assert_eq!(p.results[4].detail.as_deref(), Some("x7"));
    assert_eq!(p.tool.as_deref(), Some("nc"));
    assert!(!p.tool_missing && !p.truncated);
    assert_eq!(parse(20, out).results.len(), 20);
}

#[test]
fn parser_unknown_kind_is_unknown_and_bad_detail_dropped() {
    let p = parse(
        3,
        "SCX1|0|PWNED\nSCX1|1|OK|HAS SPACE\nSCX1|2|OK|0123456789abcdefg\n",
    );
    assert_eq!(
        kinds(&p),
        [
            ConnectivityKind::Unknown,
            ConnectivityKind::Ok,
            ConnectivityKind::Ok
        ]
    );
    assert!(p.results.iter().all(|r| r.detail.is_none()));
    // A node cannot claim NO_RESULT, and lower case or extra fields do not match the grammar.
    let q = parse(4, "SCX1|0|NO_RESULT\nSCX1|1|ok\nSCX1|2|OK|a|b\nscx1|3|OK\n");
    assert_eq!(
        kinds(&q),
        [
            ConnectivityKind::Unknown,
            ConnectivityKind::NoResult,
            ConnectivityKind::NoResult,
            ConnectivityKind::NoResult
        ]
    );
}

#[test]
fn parser_ignores_bad_index_and_marks_conflict() {
    let p = parse(
        2,
        "SCX1|-1|OK\nSCX1|x|OK\nSCX1|2|OK\nSCX1|99999999|OK\nSCX1||OK\nSCX1|1.0|OK\n",
    );
    assert_eq!(
        kinds(&p),
        [ConnectivityKind::NoResult, ConnectivityKind::NoResult]
    );
    let c = parse(2, "SCX1|0|OK\nSCX1|0|REFUSED\nSCX1|1|OK\nSCX1|1|OK\n");
    assert_eq!(kinds(&c), [ConnectivityKind::Unknown, ConnectivityKind::Ok]);
    assert_eq!(c.results[0].detail.as_deref(), Some("conflict"));
}

#[test]
fn parser_missing_rows_are_no_result_and_empty_output_all_no_result() {
    let p = parse(5, "SCX1|TOOL|ncat\nSCX1|0|OK\nSCX1|1|OK\nSCX1|2|OK\n");
    assert_eq!(p.results.len(), 5);
    assert_eq!(
        p.results
            .iter()
            .filter(|r| r.kind == ConnectivityKind::Ok)
            .count(),
        3
    );
    assert_eq!(
        p.results
            .iter()
            .filter(|r| r.kind == ConnectivityKind::NoResult)
            .count(),
        2
    );
    let e = parse(20, "");
    assert_eq!(e.results.len(), 20);
    assert!(e
        .results
        .iter()
        .all(|r| r.kind == ConnectivityKind::NoResult));
    assert!(e.tool.is_none() && !e.tool_missing);
}

#[test]
fn parser_tool_none_gives_tool_missing_and_ignores_forged_ok() {
    for out in [
        "SCX1|TOOL|none\n",
        "SCX1|TOOL|none\nSCX1|0|OK\nSCX1|1|OK\n",
        "SCX1|0|OK\nSCX1|TOOL|none\n",
    ] {
        let p = parse(2, out);
        assert!(p.tool_missing, "{out:?}");
        assert!(
            p.results
                .iter()
                .all(|r| r.kind == ConnectivityKind::NoResult),
            "{out:?}"
        );
    }
    assert!(
        TOOL_MISSING_TEXT.contains("nc")
            && TOOL_MISSING_TEXT.contains("ncat")
            && TOOL_MISSING_TEXT.contains("/dev/tcp")
    );
    // An unknown tool name is not a tool and not "none".
    let q = parse(1, "SCX1|TOOL|perl\nSCX1|0|OK\n");
    assert!(q.tool.is_none() && !q.tool_missing);
}

#[test]
fn parser_truncated_output_notice_and_no_result_after_cut() {
    let mut out = String::from("SCX1|TOOL|nc\nSCX1|0|OK\n");
    out.push_str(&"#".repeat(23_950 - out.len()));
    out.push('\n');
    out.push_str("SCX1|1|OK\n");
    out.push_str("SCX1|2|OK\n");
    out.push_str(&"SCX1|3|REFUSED".repeat(10));
    let out: String = out
        .chars()
        .chain(std::iter::repeat('x'))
        .take(24_000)
        .collect();
    assert_eq!(out.chars().count(), 24_000);
    let p = parse(4, &out);
    assert!(p.truncated);
    assert_eq!(p.results[0].kind, ConnectivityKind::Ok);
    assert_eq!(
        p.results[3].kind,
        ConnectivityKind::NoResult,
        "the cut line does not count"
    );
    let short = parse(1, "SCX1|0|OK\n");
    assert!(!short.truncated);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]
    #[test]
    fn prop_parser_never_panics_and_returns_row_count(
        bytes in proptest::collection::vec(any::<u8>(), 0..400), n in 1usize..=20
    ) {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        prop_assert_eq!(parse(n, &text).results.len(), n);
    }
    #[test]
    fn prop_parser_on_line_noise_returns_row_count(
        lines in proptest::collection::vec("(SCX1\\|)?[A-Za-z0-9|_-]{0,12}", 0..30), n in 1usize..=20
    ) {
        let p = parse(n, &lines.join("\n"));
        prop_assert_eq!(p.results.len(), n);
        for (i, r) in p.results.iter().enumerate() {
            prop_assert_eq!(r.index, i);
            if let Some(d) = &r.detail {
                prop_assert!(!d.is_empty() && d.len() <= 16);
            }
        }
    }
}

#[test]
fn result_texts_avoid_forbidden_claims_and_say_reported_by_node() {
    let all = [
        ConnectivityKind::Ok,
        ConnectivityKind::Timeout,
        ConnectivityKind::Refused,
        ConnectivityKind::Unreachable,
        ConnectivityKind::NoResult,
        ConnectivityKind::Unknown,
    ];
    for k in all {
        let t = k.meaning().to_lowercase();
        for w in [
            "secure",
            "healthy",
            "allowed",
            "reachable from elsewhere",
            "safe",
        ] {
            assert!(!t.contains(w), "{} says {w}", k.label());
        }
    }
    assert_eq!(
        ConnectivityKind::Ok.meaning(),
        "TCP connect succeeded from the node at that time"
    );
    assert!(REPORTED_BY_NODE_TEXT
        .to_lowercase()
        .contains("reported by the node"));
}

// ------------------------------------------------------------------ 7.2

#[test]
fn preset_registry_entries_have_hash_validators_and_no_free_text() {
    assert_eq!(PRESETS.len(), 1);
    for p in &PRESETS {
        assert_eq!(p.script_sha256.len(), 64);
        assert!(p.script_sha256.bytes().all(|c| c.is_ascii_hexdigit()));
        assert!(!p.has_free_text);
        assert!(!p.fields.is_empty());
        assert_eq!(p.platform, "Linux");
        // Every input field has a validator that refuses an empty value and a hostile one.
        for f in p.fields {
            assert!(!(f.validate)(""), "{}", f.name);
            assert!(!(f.validate)("; id"), "{}", f.name);
        }
        let parsed = (p.parse)(2, "SCX1|0|OK\n");
        assert_eq!(parsed.results.len(), 2);
    }
    assert_eq!(PRESETS[0].id, PRESET_ID);
    assert_eq!(PRESETS[0].script_sha256, script_sha256());
}

// ---------------------------------------------------------------- phase 1 review conditions

#[test]
fn script_is_posix_sh_and_needs_no_bash_syntax() {
    // AWS-RunShellScript may run the text under dash. Bash is used only through `bash -c` of the
    // /dev/tcp path, after `command -v bash` found it.
    let s = script();
    for t in [
        "[[",
        "=~",
        "<<<",
        "declare ",
        "local ",
        "function ",
        "${!",
        "${#!",
        "+=",
        "==",
        "<(",
        "$'",
    ] {
        assert!(!s.contains(t), "bash-only syntax {t:?}");
    }
    assert!(s.lines().all(|l| !l.starts_with("#!") || l == "#!/bin/sh"));
    assert!(s.contains("command -v bash"));
}

#[test]
fn script_probe_makes_no_connection_attempt() {
    // The only /dev/tcp use with a port that is not a row value is the probe, and its port is a
    // name that is not a service: the resolver fails before any connect.
    let s = script();
    assert!(s.contains("no_such_service"));
    assert!(!s.contains("127.0.0.1 1 "), "no loopback connect");
    for line in s.lines().filter(|l| l.contains("bash -c")) {
        let tail = line.split("bash -c ").nth(1).unwrap();
        assert!(
            tail.contains("\"$1\" \"$2\"") || tail.contains("no_such_service"),
            "{line}"
        );
    }
}

#[test]
fn strip_display_controls_removes_escapes_and_bidi_and_keeps_lines_and_tabs() {
    let dirty = "a\x1b[31mred\x1b[0m\r\nb\tc\0d\u{7}e\u{202e}f\u{2066}g\u{200f}h\u{61c}i\u{85}j";
    assert_eq!(strip_display_controls(dirty), "a[31mred[0m\nb\tcdefghij");
    assert_eq!(strip_display_controls("SCX1|0|OK\n"), "SCX1|0|OK\n");
    assert_eq!(strip_display_controls("é日本語😀"), "é日本語😀");
}

proptest! {
    #[test]
    fn prop_stripped_text_has_no_control_or_bidi(s in "\\PC{0,60}|[\\x00-\\x1f\\x7f]{0,10}") {
        let t = strip_display_controls(&s);
        prop_assert!(t.chars().all(|c| !c.is_control() || c == '\n' || c == '\t'));
        prop_assert!(!t.chars().any(|c| matches!(c as u32, 0x202a..=0x202e | 0x2066..=0x2069 | 0x200e | 0x200f | 0x61c)));
    }
}

#[test]
fn rows_decode_from_the_literal_command_text() {
    let r = ConnectivityRows::new(&rows(&[
        ("db.example", 5432),
        ("10.0.0.5", 443),
        ("::1", 22),
    ]))
    .unwrap();
    let text = r.command_text().unwrap();
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    assert_eq!(
        rows_from_command(&lines).unwrap(),
        rows(&[("db.example", 5432), ("10.0.0.5", 443), ("::1", 22)])
    );
    assert!(rows_from_command(&["echo hi".to_owned()]).is_none());
    assert!(rows_from_command(&[]).is_none());
}
