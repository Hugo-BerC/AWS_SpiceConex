//! B3 documentation checks (requirement 9.1): every message code of the closed table has a row in
//! the troubleshooting guide, and the user guide lists the 8 checks and the 7 not-checked items.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use spice_core::domain::diagnose::{Check, MsgCode, NOT_CHECKED};
use std::path::Path;

fn doc(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs")
        .join(name);
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn every_message_code_has_a_row_in_the_troubleshooting_guide() {
    let guide = doc("20-troubleshooting.md");
    let missing: Vec<&str> = MsgCode::ALL
        .iter()
        .map(|m| m.code())
        .filter(|c| !guide.contains(&format!("| `{c}` |")))
        .collect();
    assert!(missing.is_empty(), "no troubleshooting row for {missing:?}");
}

#[test]
fn the_user_guide_lists_the_checks_and_the_not_checked_items() {
    let guide = doc("19-user-guide.md");
    assert!(guide.contains("## 16. Why a node is not reachable"));
    for c in Check::ALL {
        assert!(guide.contains(&format!("`{}`", c.code())), "{}", c.code());
    }
    for m in NOT_CHECKED {
        assert!(guide.contains(m.text()), "{}", m.text());
    }
    for status in ["Problem", "Clear", "Unknown", "Note"] {
        assert!(guide.contains(&format!("| {status} |")), "{status}");
    }
}
