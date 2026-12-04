//! Spike S1: stub plugin in a PTY. Token only in the environment, resize and Ctrl+C observed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
mod common;
use exec::pty::spawn_in_pty;
use std::time::Duration;

const TOKEN: &str = "CANARY-START-SESSION-TOKEN-0123456789";

fn child_vars() -> Vec<(String, String)> {
    let mut vars = vec![(
        "AWS_SSM_START_SESSION_RESPONSE".to_string(),
        TOKEN.to_string(),
    )];
    for k in ["SystemRoot", "PATH"] {
        if let Ok(v) = std::env::var(k) {
            vars.push((k.to_string(), v));
        }
    }
    vars
}

#[test]
fn s1_token_in_env_resize_and_ctrl_c() {
    let stub = common::stub_path();
    let args = vec!["plugin".to_string()];
    assert!(args.iter().all(|a| !a.contains(TOKEN)), "token in argv");
    let mut s = spawn_in_pty(&stub, &args, &child_vars(), 24, 80).expect("spawn");

    let first = s.read_until("SIZE rows=24 cols=80", Duration::from_secs(10));
    println!("S1 initial output: {first:?}");
    assert!(
        first.contains("env_present=true"),
        "env var missing: {first:?}"
    );
    assert!(
        first.contains("token_in_argv=false"),
        "token in argv: {first:?}"
    );
    assert!(!first.contains(TOKEN), "token echoed by stub");
    assert!(
        first.contains("SIZE rows=24 cols=80"),
        "initial size: {first:?}"
    );

    s.resize(40, 120).expect("resize");
    let after = s.read_until("SIZE rows=40 cols=120", Duration::from_secs(10));
    println!("S1 after resize: {after:?}");
    assert!(
        after.contains("SIZE rows=40 cols=120"),
        "resize not observed: {after:?}"
    );

    s.write(&[0x03]).expect("write ctrl-c");
    let ctrl = s.read_until("BYTE 0x03", Duration::from_secs(5));
    let exited = s.wait_exit(Duration::from_millis(500));
    let as_byte = ctrl.contains("BYTE 0x03");
    println!("S1 ctrl-c: output={ctrl:?}");
    println!("S1 RESULT ctrl_c_as_byte={as_byte} process_exit_code_after_ctrl_c={exited:?}");
    assert!(
        as_byte || exited.is_some(),
        "Ctrl+C had no observable effect"
    );
    s.kill();
}
