//! Spike S3: `aws configure export-credentials` without a TTY, against temp config only.
//! Never reads the user's AWS files. No network: endpoint guard and IMDS disabled.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
mod common;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

// Plain "aws" is not resolved by std on this Windows setup, the explicit .exe is.
const AWS: &str = if cfg!(windows) { "aws.exe" } else { "aws" };

fn aws_available() -> bool {
    let r = Command::new(AWS)
        .arg("--version")
        .stdin(Stdio::null())
        .output();
    println!(
        "S3 probe aws --version: {:?}",
        r.as_ref().map(|o| o.status).map_err(|e| e.to_string())
    );
    r.map(|o| o.status.success()).unwrap_or(false)
}

fn temp_root() -> PathBuf {
    let p = std::env::temp_dir().join(format!("spiceconex-s3-{}", std::process::id()));
    std::fs::create_dir_all(&p).expect("mkdir");
    p
}

fn run_aws(root: &Path, profile: &str) -> Output {
    let mut cmd = Command::new(AWS);
    cmd.args([
        "configure",
        "export-credentials",
        "--profile",
        profile,
        "--format",
        "process",
    ])
    .env_clear()
    .env("AWS_CONFIG_FILE", root.join("config"))
    .env("AWS_SHARED_CREDENTIALS_FILE", root.join("credentials"))
    .env("HOME", root)
    .env("USERPROFILE", root)
    .env("AWS_ENDPOINT_URL", "http://127.0.0.1:1")
    .env("AWS_EC2_METADATA_DISABLED", "true")
    .stdin(Stdio::null());
    for k in ["PATH", "SystemRoot", "TEMP", "TMP", "PATHEXT", "ComSpec"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    cmd.output().expect("run aws")
}

fn redact(text: &str, root: &Path) -> String {
    let t = text.replace(&root.display().to_string(), "<tmp>");
    t.chars().take(600).collect()
}

#[test]
fn s3_export_credentials_profiles() {
    if !aws_available() {
        println!("S3 SKIPPED: aws CLI not found");
        return;
    }
    let ver = Command::new(AWS)
        .arg("--version")
        .output()
        .expect("version");
    println!(
        "S3 aws version: {}",
        String::from_utf8_lossy(&ver.stdout).trim()
    );

    let root = temp_root();
    let stub = common::stub_path();
    let config = format!(
        "[profile proc]\nregion = us-east-1\ncredential_process = \"{}\" cred\n\n\
         [profile sso-expired]\nregion = us-east-1\nsso_session = fake\n\
         sso_account_id = 123456789012\nsso_role_name = FakeRole\n\n\
         [sso-session fake]\nsso_start_url = https://example.invalid/start\n\
         sso_region = us-east-1\nsso_registration_scopes = sso:account:access\n",
        stub.display()
    );
    std::fs::write(root.join("config"), config).expect("config");
    std::fs::write(root.join("credentials"), "").expect("credentials");

    let ok = run_aws(&root, "proc");
    let stdout = String::from_utf8_lossy(&ok.stdout);
    println!(
        "S3 credential_process exit={:?} stderr={:?}",
        ok.status.code(),
        redact(&String::from_utf8_lossy(&ok.stderr), &root)
    );
    let exit_ok = ok.status.success();
    let keys_ok = [
        "AccessKeyId",
        "SecretAccessKey",
        "SessionToken",
        "Expiration",
    ]
    .iter()
    .all(|k| stdout.contains(k));

    let expired = run_aws(&root, "sso-expired");
    let est = redact(&String::from_utf8_lossy(&expired.stderr), &root);
    println!(
        "S3 sso-expired exit={:?} stderr={est:?}",
        expired.status.code()
    );
    println!("S3 role-chain: NOT RUN (would call STS), manual item");
    let _ = std::fs::remove_dir_all(&root);

    assert!(exit_ok, "credential_process profile failed");
    assert!(keys_ok, "missing JSON keys");
    assert!(
        !expired.status.success(),
        "expired SSO profile unexpectedly succeeded"
    );
    assert!(!est.contains("ASIA") && !est.contains("AKIA"));
}
