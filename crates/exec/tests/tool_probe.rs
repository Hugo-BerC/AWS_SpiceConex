//! `ExecToolProbe` against the stub plugin in `--version` mode. No network, no real tools.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use core::domain::preflight::Tool;
use core::error::ErrorKind;
use core::ports::ToolProbe;
use exec::ExecToolProbe;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn probe(env: &[(&str, &str)]) -> ExecToolProbe {
    ExecToolProbe {
        aws_cli_path: Some(common::stub_path()),
        plugin_path: Some(common::stub_path()),
        extra_env: env
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        timeout: None,
    }
}

#[test]
fn plugin_version_is_read() {
    let out = probe(&[("STUB_VERSION", "1.2.764.0")])
        .run_version(Tool::Plugin)
        .unwrap();
    assert_eq!(out, "1.2.764.0");
}

#[test]
fn cli_version_line_is_read() {
    let out = probe(&[("STUB_VERSION", "aws-cli/2.15.0 Python/3.11.6")])
        .run_version(Tool::AwsCli)
        .unwrap();
    assert!(out.starts_with("aws-cli/2.15.0"));
}

#[test]
fn output_is_redacted() {
    let out = probe(&[("STUB_VERSION", "1.2.764.0 AKIAABCDEFGHIJKLMNOP")])
        .run_version(Tool::Plugin)
        .unwrap();
    assert!(!out.contains("AKIAABCDEFGHIJKLMNOP"));
}

#[test]
fn nonzero_exit_is_launch_failed() {
    let e = probe(&[("STUB_VERSION_EXIT", "3")])
        .run_version(Tool::Plugin)
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::LaunchFailed);
}

#[test]
fn missing_or_relative_path_is_launch_failed() {
    let mut p = probe(&[]);
    p.plugin_path = Some(PathBuf::from("Z:/definitely/not/here/plugin"));
    assert_eq!(
        p.run_version(Tool::Plugin).unwrap_err().kind,
        ErrorKind::LaunchFailed
    );
    p.aws_cli_path = Some(PathBuf::from("aws"));
    assert_eq!(
        p.run_version(Tool::AwsCli).unwrap_err().kind,
        ErrorKind::LaunchFailed
    );
}

#[test]
fn hung_tool_times_out_and_is_killed() {
    let mut p = probe(&[("STUB_VERSION_SLEEP", "1")]);
    p.timeout = Some(Duration::from_millis(300));
    let start = Instant::now();
    let e = p.run_version(Tool::Plugin).unwrap_err();
    assert_eq!(e.kind, ErrorKind::LaunchFailed);
    assert!(e.detail_redacted.contains("timed out"));
    assert!(start.elapsed() < Duration::from_secs(10));
}
