//! Display structs of the DynamoDB and S3 pages. Every text came from AWS and goes through
//! `redact_name` here.
use serde::Serialize;
use spice_core::domain::dynamodb::{DynamoTable, DynamoTableDetail, TableIndex};
use spice_core::domain::s3::{Bucket, BucketDetail};
use spice_core::redact::redact_name;
use spice_core::services::dynamodb::TableListing;
use spice_core::services::s3::BucketListing;
use ts_rs::TS;

fn r(s: &str) -> String {
    redact_name(s)
}
fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact_name)
}
fn rv(v: &[String]) -> Vec<String> {
    v.iter().map(|s| redact_name(s)).collect()
}
#[allow(clippy::cast_precision_loss)]
fn num(n: Option<i64>) -> Option<f64> {
    n.map(|v| v as f64)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TableIndexDto {
    pub name: String,
    pub keys: String,
    pub status: Option<String>,
}
impl From<&TableIndex> for TableIndexDto {
    fn from(i: &TableIndex) -> Self {
        Self {
            name: r(&i.name),
            keys: r(&i.keys),
            status: ro(&i.status),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DynamoTableDto {
    pub name: String,
    pub arn: Option<String>,
    pub status: String,
    pub item_count: Option<f64>,
    pub size_bytes: Option<f64>,
    pub billing_mode: String,
    pub read_capacity: Option<f64>,
    pub write_capacity: Option<f64>,
    pub table_class: Option<String>,
    pub keys: String,
    pub gsis: Vec<TableIndexDto>,
    pub lsis: Vec<TableIndexDto>,
    pub stream: Option<String>,
    pub encryption: String,
    pub deletion_protection: bool,
    pub replicas: Vec<String>,
    pub created: Option<String>,
    pub problems: Vec<String>,
}
impl From<&DynamoTable> for DynamoTableDto {
    fn from(t: &DynamoTable) -> Self {
        Self {
            name: r(&t.name),
            arn: ro(&t.arn),
            status: r(&t.status),
            item_count: num(t.item_count),
            size_bytes: num(t.size_bytes),
            billing_mode: r(&t.billing_mode),
            read_capacity: num(t.read_capacity),
            write_capacity: num(t.write_capacity),
            table_class: ro(&t.table_class),
            keys: r(&t.keys),
            gsis: t.gsis.iter().map(TableIndexDto::from).collect(),
            lsis: t.lsis.iter().map(TableIndexDto::from).collect(),
            stream: ro(&t.stream),
            encryption: r(&t.encryption),
            deletion_protection: t.deletion_protection,
            replicas: rv(&t.replicas),
            created: ro(&t.created),
            problems: t.problems().iter().map(|p| (*p).to_owned()).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DynamoTableListDto {
    pub items: Vec<DynamoTableDto>,
    pub undescribed: Vec<String>,
    pub denied: Option<String>,
}
impl From<&TableListing> for DynamoTableListDto {
    fn from(l: &TableListing) -> Self {
        Self {
            items: l.items.iter().map(DynamoTableDto::from).collect(),
            undescribed: rv(&l.undescribed),
            denied: l.denied.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DynamoTableDetailDto {
    pub table: DynamoTableDto,
    pub ttl: Option<String>,
    pub pitr: Option<String>,
    pub tags: Vec<String>,
    pub notes: Vec<String>,
}
impl From<&DynamoTableDetail> for DynamoTableDetailDto {
    fn from(d: &DynamoTableDetail) -> Self {
        Self {
            table: DynamoTableDto::from(&d.table),
            ttl: ro(&d.ttl),
            pitr: ro(&d.pitr),
            tags: rv(&d.tags),
            notes: rv(&d.notes),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BucketDto {
    pub name: String,
    pub region: Option<String>,
    pub created: Option<String>,
}
impl From<&Bucket> for BucketDto {
    fn from(b: &Bucket) -> Self {
        Self {
            name: r(&b.name),
            region: ro(&b.region),
            created: ro(&b.created),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BucketListDto {
    pub items: Vec<BucketDto>,
    pub denied: Option<String>,
}
impl From<&BucketListing> for BucketListDto {
    fn from(l: &BucketListing) -> Self {
        Self {
            items: l.items.iter().map(BucketDto::from).collect(),
            denied: l.denied.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BucketDetailDto {
    pub name: String,
    pub region: String,
    pub versioning: Option<String>,
    pub mfa_delete: Option<String>,
    pub encryption: Option<String>,
    pub public_access_block: Vec<String>,
    pub policy_public: Option<bool>,
    pub object_lock: Option<String>,
    pub lifecycle_rules: Option<u32>,
    pub replication: Option<String>,
    pub logging: Option<String>,
    pub tags: Vec<String>,
    pub notes: Vec<String>,
    pub problems: Vec<String>,
}
impl From<&BucketDetail> for BucketDetailDto {
    fn from(d: &BucketDetail) -> Self {
        Self {
            name: r(&d.name),
            region: r(&d.region),
            versioning: ro(&d.versioning),
            mfa_delete: ro(&d.mfa_delete),
            encryption: ro(&d.encryption),
            public_access_block: rv(&d.public_access_block),
            policy_public: d.policy_public,
            object_lock: ro(&d.object_lock),
            lifecycle_rules: d.lifecycle_rules.and_then(|n| u32::try_from(n).ok()),
            replication: ro(&d.replication),
            logging: ro(&d.logging),
            tags: rv(&d.tags),
            notes: rv(&d.notes),
            problems: d.problems().iter().map(|p| (*p).to_owned()).collect(),
        }
    }
}
