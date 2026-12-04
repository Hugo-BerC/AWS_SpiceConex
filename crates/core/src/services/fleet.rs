//! `FleetService`: pages SSM, fetches EC2 details, joins, degrades honestly on AccessDenied.
use super::context::{ContextService, Session};
use crate::domain::context::{Generation, GenerationGate};
use crate::domain::fleet::{join, unknown_rows};
use crate::domain::fleet_inputs::SsmInstance;
use crate::domain::node::{Node, NodeKind};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// EC2 `DescribeInstances` batch size for IDs missing from the listing (design constant).
pub const EC2_BATCH: usize = 100;
const SSM_ACTION: &str = "ssm:DescribeInstanceInformation";
const EC2_ACTION: &str = "ec2:DescribeInstances";
/// Guard against a token that never ends.
const MAX_SSM_PAGES: usize = 10_000;

/// A banner for a degraded read. Names the denied IAM action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FleetWarning {
    pub action: String,
    pub message: String,
}

/// Display data for the fleet table. Holds no credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FleetSnapshot {
    pub generation: Generation,
    pub rows: Vec<Node>,
    pub ssm_calls: usize,
    pub ec2_calls: usize,
    pub warnings: Vec<FleetWarning>,
}

pub struct FleetService<A> {
    aws: Arc<A>,
    last: Mutex<Option<FleetSnapshot>>,
}

impl<A: AwsApi> FleetService<A> {
    pub fn new(aws: Arc<A>) -> Self {
        Self {
            aws,
            last: Mutex::new(None),
        }
    }

    /// Load the fleet for the current context. A credential error is retried once after a
    /// refresh (ADR-0004). `Ok(None)` means the context changed meanwhile and the result was dropped.
    pub async fn load<C: CredentialSource, S: AuditSink, K: Clock>(
        &self,
        ctx: &ContextService<A, C, S, K>,
    ) -> Result<Option<FleetSnapshot>, AppError> {
        let session = ctx.session().await?;
        match self.load_session(&session).await {
            Err(e) if e.kind == ErrorKind::CredentialError => {
                let session = ctx.refresh().await?;
                self.load_session(&session).await
            }
            other => other,
        }
    }

    /// Load for one session snapshot. Stale results are dropped.
    pub async fn load_session(&self, s: &Session) -> Result<Option<FleetSnapshot>, AppError> {
        let scope = s.scope();
        let mut snap = FleetSnapshot {
            generation: s.context.generation,
            rows: Vec::new(),
            ssm_calls: 0,
            ec2_calls: 0,
            warnings: Vec::new(),
        };
        let ssm = match self.read_ssm(s, &mut snap).await? {
            Some(v) => v,
            None => return Ok(None),
        };
        // One listing of the region (covers details, unmanaged instances and the SSM-denied case).
        snap.ec2_calls += 1;
        let mut ec2 = match self.aws.describe_instances(&scope, &[]).await {
            Ok(v) => Some(v),
            Err(e) if e.kind == ErrorKind::AccessDenied => {
                snap.warnings.push(denied(EC2_ACTION));
                None
            }
            Err(e) => return Err(e),
        };
        if let (Some(list), Some(ssm)) = (ec2.as_mut(), ssm.as_ref()) {
            let known: HashSet<String> = list.iter().map(|e| e.id.clone()).collect();
            let missing: Vec<String> = ssm
                .iter()
                .filter(|n| Node::kind_of(&n.id) == NodeKind::Ec2 && !known.contains(&n.id))
                .map(|n| n.id.clone())
                .collect();
            for batch in missing.chunks(EC2_BATCH) {
                if !s.is_current() {
                    return Ok(None);
                }
                snap.ec2_calls += 1;
                list.extend(self.aws.describe_instances(&scope, batch).await?);
            }
        }
        snap.rows = match (ssm, ec2) {
            (Some(ssm), Some(ec2)) => join(&ssm, &ec2),
            (Some(ssm), None) => join(&ssm, &[]),
            (None, Some(ec2)) => unknown_rows(&ec2),
            (None, None) => Vec::new(),
        };
        if !s.is_current() {
            return Ok(None);
        }
        *self.lock() = Some(snap.clone());
        Ok(Some(snap))
    }

    /// The last snapshot, only while it belongs to the current generation.
    pub fn current(&self, gate: &GenerationGate) -> Option<FleetSnapshot> {
        self.lock()
            .clone()
            .filter(|s| s.generation == gate.current())
    }

    async fn read_ssm(
        &self,
        s: &Session,
        snap: &mut FleetSnapshot,
    ) -> Result<Option<Option<Vec<SsmInstance>>>, AppError> {
        let scope = s.scope();
        let mut items = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_SSM_PAGES {
            if !s.is_current() {
                return Ok(None);
            }
            snap.ssm_calls += 1;
            match self
                .aws
                .describe_instance_information(&scope, token.as_deref())
                .await
            {
                Ok(page) => {
                    items.extend(page.items);
                    if page.next_token.is_none() || page.next_token == token {
                        return Ok(Some(Some(items)));
                    }
                    token = page.next_token;
                }
                Err(e) if e.kind == ErrorKind::AccessDenied => {
                    snap.warnings.push(denied(SSM_ACTION));
                    return Ok(Some(None));
                }
                Err(e) => return Err(e),
            }
        }
        Err(AppError::network("SSM paging did not terminate"))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<FleetSnapshot>> {
        self.last.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn denied(action: &str) -> FleetWarning {
    FleetWarning {
        action: action.to_owned(),
        message: format!("Access denied for {action}. Readiness may be incomplete."),
    }
}
