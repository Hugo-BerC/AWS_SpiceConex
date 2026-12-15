//! DynamoDB and S3 state of `FakeAws`: demo tables and buckets, error injection.
use crate::domain::dynamodb::{DynamoTable, TableExtras, TableIndex};
use crate::domain::s3::{Bucket, BucketDetail};
use crate::error::{AppError, ErrorKind};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct DataStoreState {
    pub enabled: bool,
    pub errors: BTreeMap<&'static str, AppError>,
}

impl DataStoreState {
    pub fn enter(&self, op: &'static str) -> Result<bool, AppError> {
        self.errors.get(op).cloned().map_or(Ok(self.enabled), Err)
    }
}

pub(crate) fn demo_tables() -> Vec<DynamoTable> {
    vec![
        DynamoTable {
            name: "orders".into(),
            arn: Some("arn:aws:dynamodb:eu-west-1:123456789012:table/orders".into()),
            status: "ACTIVE".into(),
            item_count: Some(125_000),
            size_bytes: Some(48_000_000),
            billing_mode: "PROVISIONED".into(),
            read_capacity: Some(50),
            write_capacity: Some(20),
            table_class: Some("STANDARD".into()),
            keys: "customer_id (HASH), order_id (RANGE)".into(),
            gsis: vec![TableIndex {
                name: "by-status".into(),
                keys: "status (HASH)".into(),
                status: Some("ACTIVE".into()),
            }],
            lsis: Vec::new(),
            stream: Some("NEW_AND_OLD_IMAGES".into()),
            encryption: "KMS (ENABLED)".into(),
            deletion_protection: true,
            replicas: vec!["us-east-1 (ACTIVE)".into()],
            created: Some("2025-03-01T10:00:00Z".into()),
        },
        DynamoTable {
            name: "sessions".into(),
            arn: Some("arn:aws:dynamodb:eu-west-1:123456789012:table/sessions".into()),
            status: "ACTIVE".into(),
            item_count: Some(3_400),
            size_bytes: Some(900_000),
            billing_mode: "PAY_PER_REQUEST".into(),
            keys: "session_id (HASH)".into(),
            encryption: "AWS owned key".into(),
            created: Some("2026-01-10T08:00:00Z".into()),
            ..DynamoTable::default()
        },
    ]
}

pub(crate) fn demo_table_extras(name: &str) -> TableExtras {
    if name == "sessions" {
        TableExtras {
            ttl: Some("ENABLED (attribute expires_at)".into()),
            pitr: Some("DISABLED".into()),
            tags: vec!["team=web".into()],
            notes: Vec::new(),
        }
    } else {
        TableExtras {
            ttl: Some("DISABLED".into()),
            pitr: Some("ENABLED (restore window 35 days)".into()),
            tags: vec!["team=shop".into(), "env=prod".into()],
            notes: Vec::new(),
        }
    }
}

pub(crate) fn demo_buckets() -> Vec<Bucket> {
    vec![
        Bucket {
            name: "demo-logs-eu".into(),
            region: None,
            created: Some("2024-05-01T00:00:00Z".into()),
        },
        Bucket {
            name: "demo-site-us".into(),
            region: Some("us-east-1".into()),
            created: Some("2025-02-01T00:00:00Z".into()),
        },
    ]
}

pub(crate) fn demo_bucket_region(name: &str) -> Result<String, AppError> {
    match name {
        "demo-logs-eu" => Ok("eu-west-1".into()),
        "demo-site-us" => Ok("us-east-1".into()),
        _ => Err(AppError::new(
            ErrorKind::NotFound,
            "Bucket not found",
            "",
            true,
        )),
    }
}

pub(crate) fn demo_bucket_detail(region: &str, name: &str) -> Result<BucketDetail, AppError> {
    demo_bucket_region(name)?;
    let flags = |on: bool| {
        [
            "BlockPublicAcls",
            "IgnorePublicAcls",
            "BlockPublicPolicy",
            "RestrictPublicBuckets",
        ]
        .iter()
        .map(|f| format!("{f}: {}", if on { "on" } else { "off" }))
        .collect()
    };
    Ok(if name == "demo-logs-eu" {
        BucketDetail {
            name: name.into(),
            region: region.into(),
            versioning: Some("Enabled".into()),
            mfa_delete: Some("Disabled".into()),
            encryption: Some("aws:kms, bucket key on".into()),
            public_access_block: flags(true),
            policy_public: Some(false),
            object_lock: None,
            lifecycle_rules: Some(2),
            replication: None,
            logging: None,
            tags: vec!["team=ops".into()],
            notes: Vec::new(),
        }
    } else {
        BucketDetail {
            name: name.into(),
            region: region.into(),
            versioning: Some("Never enabled".into()),
            encryption: Some("AES256".into()),
            public_access_block: flags(false),
            policy_public: Some(true),
            logging: Some("to demo-logs-eu/site/".into()),
            notes: vec!["Replication: not configured".into()],
            ..BucketDetail::default()
        }
    })
}
