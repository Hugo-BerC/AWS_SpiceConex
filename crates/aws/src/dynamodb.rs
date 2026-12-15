//! DynamoDB reads (read client): `ListTables`, `DescribeTable`, `DescribeTimeToLive`,
//! `DescribeContinuousBackups` and `ListTagsOfResource`.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_dynamodb as ddb;
use core::domain::dynamodb::{validate_table_name, DynamoTable, TableExtras, TableIndex};
use core::error::{AppError, ErrorKind};
use core::ports::Scope;

/// IAM actions of the DynamoDB page, for documentation. Not compared with `policies/` (owner
/// direction: no policy work in this change).
pub const DYNAMODB_ACTIONS: &[&str] = &[
    "dynamodb:ListTables",
    "dynamodb:DescribeTable",
    "dynamodb:DescribeTimeToLive",
    "dynamodb:DescribeContinuousBackups",
    "dynamodb:ListTagsOfResource",
];

const MAX_TABLES: usize = 5_000;

fn keys(k: &[ddb::types::KeySchemaElement]) -> String {
    k.iter()
        .map(|e| format!("{} ({})", e.attribute_name(), e.key_type().as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn table_from(t: &ddb::types::TableDescription) -> DynamoTable {
    let billing = t
        .billing_mode_summary()
        .and_then(|b| b.billing_mode())
        .map_or("PROVISIONED", |m| m.as_str())
        .to_owned();
    let throughput = t.provisioned_throughput();
    DynamoTable {
        name: t.table_name().unwrap_or_default().to_owned(),
        arn: t.table_arn().map(str::to_owned),
        status: t
            .table_status()
            .map_or("UNKNOWN", |s| s.as_str())
            .to_owned(),
        item_count: t.item_count(),
        size_bytes: t.table_size_bytes(),
        read_capacity: throughput
            .and_then(|p| p.read_capacity_units())
            .filter(|_| billing == "PROVISIONED"),
        write_capacity: throughput
            .and_then(|p| p.write_capacity_units())
            .filter(|_| billing == "PROVISIONED"),
        billing_mode: billing,
        table_class: t
            .table_class_summary()
            .and_then(|c| c.table_class())
            .map(|c| c.as_str().to_owned()),
        keys: keys(t.key_schema()),
        gsis: t
            .global_secondary_indexes()
            .iter()
            .map(|g| TableIndex {
                name: g.index_name().unwrap_or_default().to_owned(),
                keys: keys(g.key_schema()),
                status: g.index_status().map(|s| s.as_str().to_owned()),
            })
            .collect(),
        lsis: t
            .local_secondary_indexes()
            .iter()
            .map(|l| TableIndex {
                name: l.index_name().unwrap_or_default().to_owned(),
                keys: keys(l.key_schema()),
                status: None,
            })
            .collect(),
        stream: t
            .stream_specification()
            .filter(|s| s.stream_enabled())
            .map(|s| {
                s.stream_view_type()
                    .map_or("ENABLED", |v| v.as_str())
                    .to_owned()
            }),
        encryption: t.sse_description().map_or_else(
            || "AWS owned key".to_owned(),
            |s| {
                format!(
                    "{} ({})",
                    s.sse_type().map_or("SSE", |x| x.as_str()),
                    s.status().map_or("unknown", |x| x.as_str())
                )
            },
        ),
        deletion_protection: t.deletion_protection_enabled().unwrap_or(false),
        replicas: t
            .replicas()
            .iter()
            .map(|r| {
                format!(
                    "{} ({})",
                    r.region_name().unwrap_or_default(),
                    r.replica_status().map_or("unknown", |s| s.as_str())
                )
            })
            .collect(),
        created: t.creation_date_time().map(ToString::to_string),
    }
}

fn note(part: &str, e: &AppError) -> String {
    if e.kind == ErrorKind::AccessDenied {
        format!("{part}: access denied")
    } else {
        format!("{part}: {}", e.user_message)
    }
}

impl SdkAws {
    fn ddb(&self, scope: &Scope<'_>) -> ddb::Client {
        ddb::Client::new(&self.sdk_config(scope))
    }

    pub(crate) async fn do_list_dynamodb_tables(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<String>, AppError> {
        let client = self.ddb(scope);
        let mut out = Vec::new();
        let mut start: Option<String> = None;
        loop {
            let page = client
                .list_tables()
                .set_exclusive_start_table_name(start.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("dynamodb:ListTables", &e))?;
            out.extend(page.table_names().iter().cloned());
            start = page.last_evaluated_table_name().map(str::to_owned);
            if start.is_none() || out.len() >= MAX_TABLES {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_dynamodb_table(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> Result<DynamoTable, AppError> {
        validate_table_name(name)?;
        let out = self
            .ddb(scope)
            .describe_table()
            .table_name(name)
            .send()
            .await
            .map_err(|e| map_sdk_error("dynamodb:DescribeTable", &e))?;
        out.table()
            .map(table_from)
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "Table not found", "", true))
    }

    pub(crate) async fn do_dynamodb_table_extras(
        &self,
        scope: &Scope<'_>,
        name: &str,
        arn: Option<&str>,
    ) -> Result<TableExtras, AppError> {
        validate_table_name(name)?;
        let client = self.ddb(scope);
        let mut notes = Vec::new();
        let ttl = match client.describe_time_to_live().table_name(name).send().await {
            Ok(o) => o.time_to_live_description().map(|d| {
                let status = d.time_to_live_status().map_or("unknown", |s| s.as_str());
                match d.attribute_name() {
                    Some(a) => format!("{status} (attribute {a})"),
                    None => status.to_owned(),
                }
            }),
            Err(e) => {
                notes.push(note(
                    "TTL",
                    &map_sdk_error("dynamodb:DescribeTimeToLive", &e),
                ));
                None
            }
        };
        let pitr = match client
            .describe_continuous_backups()
            .table_name(name)
            .send()
            .await
        {
            Ok(o) => o
                .continuous_backups_description()
                .and_then(|d| d.point_in_time_recovery_description())
                .map(|p| {
                    let status = p
                        .point_in_time_recovery_status()
                        .map_or("unknown", |s| s.as_str());
                    match p.recovery_period_in_days() {
                        Some(d) => format!("{status} (restore window {d} days)"),
                        None => status.to_owned(),
                    }
                }),
            Err(e) => {
                notes.push(note(
                    "Point-in-time recovery",
                    &map_sdk_error("dynamodb:DescribeContinuousBackups", &e),
                ));
                None
            }
        };
        let mut tags = Vec::new();
        if let Some(arn) = arn {
            match client
                .list_tags_of_resource()
                .resource_arn(arn)
                .send()
                .await
            {
                Ok(o) => tags.extend(
                    o.tags()
                        .iter()
                        .map(|t| format!("{}={}", t.key(), t.value())),
                ),
                Err(e) => notes.push(note(
                    "Tags",
                    &map_sdk_error("dynamodb:ListTagsOfResource", &e),
                )),
            }
        }
        Ok(TableExtras {
            ttl,
            pitr,
            tags,
            notes,
        })
    }
}
