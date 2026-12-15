//! `CliConfigFile` against the stub `aws`: argv of `configure get` and `configure set`, and the
//! backup copy. `AWS_CONFIG_FILE` always points at a temp file; the real config is never used.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use auth::{AwsCliConfig, CliConfigFile};
use core::error::ErrorKind;
use core::ports::AwsConfigFile;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn file_for(dir: &Path, listing: &Path, log: &Path, cfg: &Path) -> CliConfigFile {
    let _ = dir;
    CliConfigFile::new(AwsCliConfig {
        program: Some(common::stub_path()),
        leading_args: vec!["aws-list".to_owned(), listing.to_str().unwrap().to_owned()],
        config_file: Some(cfg.to_path_buf()),
        extra_env: vec![(OsString::from("STUB_ARGV_LOG"), log.as_os_str().to_owned())],
        ..AwsCliConfig::default()
    })
}

fn rig(name: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let dir = common::temp_dir(name);
    let listing = dir.join("list.txt");
    std::fs::write(&listing, "default\ndev\ndev|sso_account_id\n").unwrap();
    let log = dir.join("argv.log");
    std::fs::write(&log, "").unwrap();
    let cfg = dir.join("config");
    let _ = std::fs::remove_file(&cfg);
    (dir, listing, log, cfg)
}

#[test]
fn set_runs_configure_set_with_an_argument_vector() {
    common::run(async {
        let (dir, listing, log, cfg) = rig("cfg-set");
        let f = file_for(&dir, &listing, &log, &cfg);
        f.set(
            "Shared-Services",
            "sso_start_url",
            "https://x.awsapps.com/start",
        )
        .await
        .unwrap();
        f.set("Shared-Services", "output", "json").await.unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                format!(
                    "aws-list {} configure set sso_start_url https://x.awsapps.com/start --profile Shared-Services",
                    listing.display()
                ),
                format!(
                    "aws-list {} configure set output json --profile Shared-Services",
                    listing.display()
                ),
            ]
        );
        assert_eq!(f.path(), Some(cfg.display().to_string()));
    });
}

#[test]
fn read_uses_configure_get_and_maps_unset_to_none() {
    common::run(async {
        let (dir, listing, log, cfg) = rig("cfg-read");
        let f = file_for(&dir, &listing, &log, &cfg);
        let got = f
            .read(&["dev".to_owned()], &["sso_account_id", "sso_session"])
            .await
            .unwrap();
        assert_eq!(got, vec![vec![Some("x".to_owned()), None]]);
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("configure get sso_account_id --profile dev"));
        assert!(text.contains("configure get sso_session --profile dev"));
    });
}

#[test]
fn backup_copies_the_file_and_reports_none_without_a_file() {
    common::run(async {
        let (dir, listing, log, cfg) = rig("cfg-backup");
        let f = file_for(&dir, &listing, &log, &cfg);
        assert_eq!(f.backup(".spiceconex-backup-T").await.unwrap(), None);
        std::fs::write(&cfg, "[profile a]\nregion = eu-west-1\n").unwrap();
        let b1 = f.backup(".spiceconex-backup-T").await.unwrap().unwrap();
        let b2 = f.backup(".spiceconex-backup-T").await.unwrap().unwrap();
        assert!(b1.ends_with("config.spiceconex-backup-T"));
        assert!(b2.ends_with("config.spiceconex-backup-T-2"));
        assert_eq!(
            std::fs::read_to_string(&b1).unwrap(),
            "[profile a]\nregion = eu-west-1\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn a_failing_set_is_an_error_with_redacted_stderr() {
    common::run(async {
        let (dir, listing, log, cfg) = rig("cfg-fail");
        let mut c = AwsCliConfig {
            program: Some(common::stub_path()),
            leading_args: vec!["aws-list".to_owned(), listing.to_str().unwrap().to_owned()],
            config_file: Some(cfg.clone()),
            ..AwsCliConfig::default()
        };
        c.extra_env = vec![
            (OsString::from("STUB_SET_FAIL"), OsString::from("1")),
            (OsString::from("STUB_ARGV_LOG"), log.into_os_string()),
        ];
        let e = CliConfigFile::new(c)
            .set("a", "region", "eu-west-1")
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::CredentialError);
        assert!(e.detail_redacted.contains("could not write config"));
        let _ = std::fs::remove_dir_all(&dir);
    });
}
