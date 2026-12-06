//! Property tests for the plugin output parser and the piped line reader (B44). No process is
//! started: `read_redacted_lines` is the same code `ExecHost` runs on the child's pipes.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use exec::plugin_output::{
    classify_line, read_redacted_lines, redacted_excerpt, LineKind, LINE_MAX, MAX_EXCERPT_CHARS,
    WAITING_LINE,
};
use proptest::prelude::*;
use std::io::Cursor;
#[macro_use]
#[path = "../../core/tests/support/props.rs"]
mod props;

fn lines_of(bytes: Vec<u8>) -> Vec<String> {
    let mut out = Vec::new();
    read_redacted_lines(Cursor::new(bytes), |l| {
        out.push(l);
        true
    });
    out
}

/// True when any window of `len` characters of `secret` appears in `hay`.
fn leaks_fragment(hay: &str, secret: &str, len: usize) -> bool {
    let chars: Vec<char> = secret.chars().collect();
    chars
        .windows(len)
        .any(|w| hay.contains(&w.iter().collect::<String>()))
}

/// Filler of exactly `n` ASCII bytes made of short words, ending in a space.
fn filler(n: usize) -> String {
    let mut s: String = "ab cd ef ".chars().cycle().take(n).collect();
    if let Some(last) = s.pop() {
        let _ = last;
        s.push(' ');
    }
    s
}

props! {
    fn prop_classify_line_never_panics(s in "\\PC{0,200}") {
        let _ = classify_line(&s);
    }

    fn prop_waiting_line_detected_with_arbitrary_prefix_and_suffix_noise_per_documented_form(
        pre in "[^\\n]{0,40}",
        post in "[^\\n]{0,40}",
        form in prop_oneof![Just(WAITING_LINE.to_owned()), Just(format!("{WAITING_LINE}...")), Just(format!("{WAITING_LINE}."))],
    ) {
        check_eq!(classify_line(&format!("{pre}{form}{post}")), LineKind::Waiting);
    }

    fn prop_lines_without_the_waiting_text_are_other(s in "\\PC{0,200}") {
        assume!(!s.contains(WAITING_LINE));
        check_eq!(classify_line(&s), LineKind::Other);
    }

    fn prop_redacted_excerpt_is_at_most_max_chars_and_contains_no_seeded_secret(
        pre in "[a-z ]{0,60}",
        id in "(AKIA|ASIA)[A-Z0-9]{16}",
        value in "Zq9[A-Za-z0-9]{8,20}",
        run in "[A-Za-z0-9+/]{40,80}",
        ctrl in proptest::collection::vec(0u8..32, 0..5),
        max in 1usize..3000,
    ) {
        let ctrl: String = ctrl.into_iter().map(char::from).collect();
        let text = format!("{pre} {id} SessionToken={value} {run} {ctrl} end");
        let e = redacted_excerpt(&text, max);
        check!(e.chars().count() <= max + 3);
        check!(!e.contains(&id));
        check!(!e.contains(&value));
        check!(!e.contains(&run));
        check!(e.chars().all(|c| !c.is_control() || c == '\n' || c == '\t'));
    }

    fn prop_reader_never_panics_and_caps_every_line(bytes in proptest::collection::vec(any::<u8>(), 0..20000)) {
        for l in lines_of(bytes) {
            check!(l.chars().count() <= MAX_EXCERPT_CHARS + 3);
        }
    }

    fn prop_reader_splits_short_lines_exactly(words in proptest::collection::vec("[a-z]{0,20}", 0..30)) {
        let input = words.iter().map(|w| format!("{w}\n")).collect::<String>();
        check_eq!(lines_of(input.into_bytes()), words);
    }

    fn prop_secret_straddling_8192_byte_split_is_redacted(
        k in 1usize..20,
        id in "(AKIA|ASIA)[A-Z0-9]{16}",
        pad in 0usize..3,
    ) {
        // The access key ID starts `k` bytes before the split point.
        let mut text = filler(LINE_MAX - k - pad);
        text.push_str(&" ".repeat(pad));
        text.push_str(&id);
        text.push_str(" tail\nnext line\n");
        let out = lines_of(text.into_bytes());
        for l in &out {
            check!(!leaks_fragment(l, &id, 10));
        }
        check_eq!(out.last().map(String::as_str), Some("next line"));
    }

    fn prop_value_straddling_8192_byte_split_is_redacted(
        key in prop_oneof![Just("SessionToken"), Just("aws_secret_access_key"), Just("TokenValue")],
        value in "Zq9[A-Za-z0-9]{27,36}",
        into_value in 1usize..25,
    ) {
        let kv = format!("{key}={value}");
        // The split falls `into_value` characters after the `=`.
        let start = LINE_MAX - (key.len() + 1 + into_value);
        let mut text = filler(start);
        text.push_str(&kv);
        text.push_str(" tail\nnext line\n");
        let out = lines_of(text.into_bytes());
        for l in &out {
            check!(!leaks_fragment(l, &value, 10));
        }
        check_eq!(out.last().map(String::as_str), Some("next line"));
    }
}

/// B44 minimal case: the access key ID is cut after 5 characters by the 8192 byte line limit.
/// Before the fix the first half stayed in line one and the second half opened line two, both
/// unredacted.
#[test]
fn regression_b44_secret_straddles_line_split() {
    let id = "AKIAABCDEFGHIJKLMNOP";
    let mut text = filler(LINE_MAX - 5);
    text.push_str(id);
    text.push_str(" tail\nnext line\n");
    let out = lines_of(text.into_bytes());
    for l in &out {
        assert!(!l.contains("FGHIJKLMNOP"), "second part leaked: {l}");
        assert!(!l.contains("AKIAA"), "first part leaked: {l}");
    }
    assert_eq!(out.last().map(String::as_str), Some("next line"));
}
