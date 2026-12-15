//! `DynamoDbService`: DynamoDB tables of the context region (read-only, Inspect class, no audit
//! record). A refused list becomes a message for the page.
use super::context::{ContextService, Session};
use crate::domain::dynamodb::{
    validate_table_name, DynamoTable, DynamoTableDetail, MAX_DESCRIBED_TABLES,
};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableListing {
    pub items: Vec<DynamoTable>,
    /// Names beyond the ones described, or whose describe failed.
    pub undescribed: Vec<String>,
    pub denied: Option<String>,
}

pub struct DynamoDbService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
}

fn current(s: &Session) -> Result<(), AppError> {
    if s.is_current() {
        Ok(())
    } else {
        Err(AppError::cancelled())
    }
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> DynamoDbService<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>) -> Self {
        Self { ctx, aws }
    }

    /// Every table: `ListTables`, then `DescribeTable` for up to 200 of them.
    pub async fn tables(&self) -> Result<TableListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self.aws.list_dynamodb_tables(&session.scope()).await;
        if r.as_ref()
            .is_err_and(|e| e.kind == ErrorKind::CredentialError)
        {
            session = self.ctx.refresh().await?;
            r = self.aws.list_dynamodb_tables(&session.scope()).await;
        }
        let names = match r {
            Ok(n) => n,
            Err(e) if e.kind == ErrorKind::AccessDenied => {
                return Ok(TableListing {
                    denied: Some(
                        "Access denied: this identity cannot call dynamodb:ListTables".to_owned(),
                    ),
                    ..TableListing::default()
                })
            }
            Err(e) => return Err(e),
        };
        current(&session)?;
        let mut out = TableListing::default();
        for (i, name) in names.iter().enumerate() {
            if i >= MAX_DESCRIBED_TABLES {
                out.undescribed.push(name.clone());
                continue;
            }
            match self
                .aws
                .describe_dynamodb_table(&session.scope(), name)
                .await
            {
                Ok(t) => out.items.push(t),
                Err(_) => out.undescribed.push(name.clone()),
            }
            current(&session)?;
        }
        Ok(out)
    }

    /// One table with TTL, point-in-time recovery and tags.
    pub async fn table(&self, name: &str) -> Result<DynamoTableDetail, AppError> {
        validate_table_name(name)?;
        let session = self.ctx.session().await?;
        let table = self
            .aws
            .describe_dynamodb_table(&session.scope(), name)
            .await?;
        let extras = self
            .aws
            .dynamodb_table_extras(&session.scope(), name, table.arn.as_deref())
            .await?;
        current(&session)?;
        Ok(DynamoTableDetail {
            table,
            ttl: extras.ttl,
            pitr: extras.pitr,
            tags: extras.tags,
            notes: extras.notes,
        })
    }
}

#[cfg(all(test, feature = "fakes"))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::domain::patterns::ContextPatterns;
    use crate::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit};
    use crate::ports::{Identity, ProfileInfo, ProfileKind};
    use crate::services::audit::AuditService;
    type Svc = DynamoDbService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
    async fn setup() -> (Svc, Arc<FakeAws>) {
        let aws = Arc::new(FakeAws::new(Identity {
            account_id: "123456789012".into(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".into(),
        }));
        aws.use_demo_data_stores();
        let sink = Arc::new(MemoryAudit::new());
        let clock = Arc::new(FakeClock::new(time::OffsetDateTime::now_utc()));
        let audit = Arc::new(AuditService::new(sink, clock.clone()));
        let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
            name: "dev".into(),
            kind: ProfileKind::Sso,
        }]));
        let ctx = Arc::new(ContextService::new(
            aws.clone(),
            creds,
            audit,
            clock,
            ContextPatterns::default(),
        ));
        ctx.select_context("dev", "eu-west-1").await.unwrap();
        (DynamoDbService::new(ctx, aws.clone()), aws)
    }

    #[tokio::test]
    async fn lists_and_describes_tables_with_extras() {
        let (svc, aws) = setup().await;
        let l = svc.tables().await.unwrap();
        assert_eq!(l.items.len(), 2);
        assert!(l.items.iter().any(|t| t.billing_mode == "PAY_PER_REQUEST"));
        let d = svc.table("orders").await.unwrap();
        assert_eq!(d.table.gsis.len(), 1);
        assert!(d.ttl.is_some() && d.pitr.is_some());
        assert!(svc.table("a b").await.is_err());
        aws.set_data_store_error(
            "list_dynamodb_tables",
            Some(AppError::access_denied("dynamodb:ListTables", "no")),
        );
        assert!(svc.tables().await.unwrap().denied.is_some());
    }
}
