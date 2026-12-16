//! `InstanceDetailService`: one EC2 instance in detail, one section at a time, plus the Compute
//! Optimizer recommendations (read-only, Inspect class, no audit record). A refused call becomes a
//! message for that section while the others keep working. A context change drops late results.
use super::context::{ContextService, Session};
use crate::domain::instance_detail::{
    encryption_summary, instance_arn, is_deprecated, merge_volumes, profile_name, volume_arn,
    AmiInfo, Eni, InstanceFacts, InstanceRecommendation, Section, SecurityGroup, StatusChecks,
    SubnetInfo, VolumeDetail, VolumeRecommendation,
};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AmiView {
    pub image_id: Option<String>,
    pub ami: Option<AmiInfo>,
    pub deprecated: bool,
    /// The instance names an image that `DescribeImages` does not return.
    pub deregistered: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StorageView {
    pub root_device: Option<String>,
    pub volumes: Vec<VolumeDetail>,
    pub instance_store: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SecurityView {
    pub groups: Vec<SecurityGroup>,
    /// `(id, name)` of the groups, shown when the rules could not be read.
    pub group_ids: Vec<(String, String)>,
    pub instance_profile_arn: Option<String>,
    pub instance_profile_name: Option<String>,
    pub key_name: Option<String>,
    pub imds_tokens: Option<String>,
    pub imds_hop_limit: Option<u32>,
    pub imds_endpoint: Option<String>,
    pub encryption: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetworkView {
    pub vpc_id: Option<String>,
    pub subnet_id: Option<String>,
    pub subnet: Option<SubnetInfo>,
    pub private_ip: Option<String>,
    pub private_dns: Option<String>,
    pub public_ip: Option<String>,
    pub public_dns: Option<String>,
    pub source_dest_check: Option<bool>,
    pub elastic_ips: Vec<String>,
    pub enis: Vec<Eni>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonitoringView {
    pub detailed: Option<String>,
    pub checks: Option<StatusChecks>,
}
/// One section. Only the field of the requested section is filled.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DetailView {
    pub not_found: bool,
    /// The main call of the section was refused: nothing else is shown.
    pub denied: Option<String>,
    /// A secondary call was refused: the section is shown without that part.
    pub notes: Vec<String>,
    pub summary: Option<InstanceFacts>,
    pub ami: Option<AmiView>,
    pub storage: Option<StorageView>,
    pub security: Option<SecurityView>,
    pub network: Option<NetworkView>,
    pub monitoring: Option<MonitoringView>,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recommendations {
    pub instance: Option<InstanceRecommendation>,
    pub instance_note: Option<String>,
    pub volumes: Vec<VolumeRecommendation>,
    pub volumes_note: Option<String>,
    /// The account has not opted in to Compute Optimizer.
    pub opt_in_required: bool,
}

pub struct InstanceDetailService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
    clock: Arc<K>,
}

fn denied_text(action: &str) -> String {
    format!("Access denied: this identity cannot call {action}")
}
/// `Ok(Some(value))`, or `Ok(None)` with a note added when the call was refused.
fn soft<T>(
    r: Result<T, AppError>,
    action: &str,
    notes: &mut Vec<String>,
) -> Result<Option<T>, AppError> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind == ErrorKind::AccessDenied => {
            notes.push(denied_text(action));
            Ok(None)
        }
        Err(e) => Err(e),
    }
}
fn is_opt_in(e: &AppError) -> bool {
    e.kind == ErrorKind::Unsupported && e.detail_redacted.contains("OptInRequiredException")
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> InstanceDetailService<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>, clock: Arc<K>) -> Self {
        Self { ctx, aws, clock }
    }

    /// One section of one instance. A credential error is retried once after a refresh.
    pub async fn section(
        &self,
        instance_id: &str,
        section: Section,
    ) -> Result<DetailView, AppError> {
        let session = self.ctx.session().await?;
        let result = match self.load(&session, instance_id, section).await {
            Err(e) if e.kind == ErrorKind::CredentialError => {
                let session = self.ctx.refresh().await?;
                self.load(&session, instance_id, section).await
            }
            other => other,
        };
        // One line per tab load for the Log panel: what was asked and how it ended. No values.
        let outcome = match &result {
            Ok(v) if v.not_found => "not found".to_owned(),
            Ok(v) if v.denied.is_some() => "access denied".to_owned(),
            Ok(v) if !v.notes.is_empty() => format!("ok with {} notes", v.notes.len()),
            Ok(_) => "ok".to_owned(),
            Err(e) => format!("failed ({:?})", e.kind),
        };
        crate::applog::info(
            "instance-detail",
            &format!("{instance_id} {section:?}: {outcome}"),
        );
        result
    }

    async fn load(&self, s: &Session, id: &str, section: Section) -> Result<DetailView, AppError> {
        let scope = s.scope();
        let facts = match self.aws.describe_instance_facts(&scope, id).await {
            Ok(Some(f)) => f,
            Ok(None) => {
                return Ok(DetailView {
                    not_found: true,
                    ..DetailView::default()
                })
            }
            Err(e) if e.kind == ErrorKind::AccessDenied => {
                return Ok(DetailView {
                    denied: Some(denied_text("ec2:DescribeInstances")),
                    ..DetailView::default()
                })
            }
            Err(e) => return Err(e),
        };
        let mut view = DetailView::default();
        match section {
            Section::Summary => view.summary = Some(facts),
            Section::Ami => view.ami = Some(self.ami(s, &facts, &mut view.notes).await?),
            Section::Storage => {
                view.storage = Some(self.storage(s, &facts, &mut view.notes).await?)
            }
            Section::Security => {
                view.security = Some(self.security(s, &facts, &mut view.notes).await?);
            }
            Section::Network => {
                view.network = Some(self.network(s, &facts, &mut view.notes).await?)
            }
            Section::Monitoring => {
                view.monitoring = Some(self.monitoring(s, &facts, &mut view.notes).await?);
            }
        }
        if s.is_current() {
            Ok(view)
        } else {
            Err(AppError::cancelled())
        }
    }

    async fn ami(
        &self,
        s: &Session,
        f: &InstanceFacts,
        notes: &mut Vec<String>,
    ) -> Result<AmiView, AppError> {
        let Some(image_id) = f.image_id.clone() else {
            return Ok(AmiView::default());
        };
        let r = self.aws.describe_image(&s.scope(), &image_id).await;
        let found = soft(r, "ec2:DescribeImages", notes)?;
        let ami = found.flatten();
        let deregistered = ami.is_none() && notes.is_empty();
        let deprecated = ami
            .as_ref()
            .is_some_and(|a| is_deprecated(a, self.clock.now()));
        Ok(AmiView {
            image_id: Some(image_id),
            ami,
            deprecated,
            deregistered,
        })
    }

    async fn volumes(
        &self,
        s: &Session,
        f: &InstanceFacts,
        notes: &mut Vec<String>,
    ) -> Result<Option<Vec<VolumeDetail>>, AppError> {
        let r = self.aws.describe_instance_volumes(&s.scope(), &f.id).await;
        Ok(soft(r, "ec2:DescribeVolumes", notes)?.map(|v| merge_volumes(v, &f.block_devices)))
    }

    async fn storage(
        &self,
        s: &Session,
        f: &InstanceFacts,
        notes: &mut Vec<String>,
    ) -> Result<StorageView, AppError> {
        let volumes = match self.volumes(s, f, notes).await? {
            Some(v) => v,
            // Without DescribeVolumes the mapping still names each volume and its device.
            None => f
                .block_devices
                .iter()
                .map(|m| VolumeDetail {
                    id: m.volume_id.clone(),
                    device: Some(m.device.clone()),
                    delete_on_termination: m.delete_on_termination,
                    state: "unknown".to_owned(),
                    ..VolumeDetail::default()
                })
                .collect(),
        };
        // Instance store volumes are only visible in the image mapping. Best effort.
        let instance_store = match &f.image_id {
            Some(img) => match self.aws.describe_image(&s.scope(), img).await {
                Ok(Some(a)) => a.instance_store,
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        Ok(StorageView {
            root_device: f.root_device_name.clone(),
            volumes,
            instance_store,
        })
    }

    async fn security(
        &self,
        s: &Session,
        f: &InstanceFacts,
        notes: &mut Vec<String>,
    ) -> Result<SecurityView, AppError> {
        let ids: Vec<String> = f.security_groups.iter().map(|(id, _)| id.clone()).collect();
        let groups = if ids.is_empty() {
            Vec::new()
        } else {
            let r = self.aws.describe_security_groups(&s.scope(), &ids).await;
            soft(r, "ec2:DescribeSecurityGroups", notes)?.unwrap_or_default()
        };
        let encryption = self
            .volumes(s, f, notes)
            .await?
            .map(|v| encryption_summary(&v));
        Ok(SecurityView {
            groups,
            group_ids: f.security_groups.clone(),
            instance_profile_name: f
                .instance_profile_arn
                .as_deref()
                .and_then(profile_name)
                .map(str::to_owned),
            instance_profile_arn: f.instance_profile_arn.clone(),
            key_name: f.key_name.clone(),
            imds_tokens: f.imds_tokens.clone(),
            imds_hop_limit: f.imds_hop_limit,
            imds_endpoint: f.imds_endpoint.clone(),
            encryption,
        })
    }

    async fn network(
        &self,
        s: &Session,
        f: &InstanceFacts,
        notes: &mut Vec<String>,
    ) -> Result<NetworkView, AppError> {
        let mut subnet_ids: Vec<String> =
            f.enis.iter().filter_map(|e| e.subnet_id.clone()).collect();
        subnet_ids.extend(f.subnet_id.clone());
        subnet_ids.sort();
        subnet_ids.dedup();
        let subnets = if subnet_ids.is_empty() {
            Vec::new()
        } else {
            let r = self.aws.describe_subnets(&s.scope(), &subnet_ids).await;
            soft(r, "ec2:DescribeSubnets", notes)?.unwrap_or_default()
        };
        let r = self
            .aws
            .describe_instance_addresses(&s.scope(), &f.id)
            .await;
        let elastic_ips = soft(r, "ec2:DescribeAddresses", notes)?.unwrap_or_default();
        Ok(NetworkView {
            vpc_id: f.vpc_id.clone(),
            subnet: subnets
                .into_iter()
                .find(|x| Some(&x.id) == f.subnet_id.as_ref()),
            subnet_id: f.subnet_id.clone(),
            private_ip: f.private_ip.clone(),
            private_dns: f.private_dns.clone(),
            public_ip: f.public_ip.clone(),
            public_dns: f.public_dns.clone(),
            source_dest_check: f.source_dest_check,
            elastic_ips,
            enis: f.enis.clone(),
        })
    }

    async fn monitoring(
        &self,
        s: &Session,
        f: &InstanceFacts,
        notes: &mut Vec<String>,
    ) -> Result<MonitoringView, AppError> {
        let r = self.aws.describe_instance_status(&s.scope(), &f.id).await;
        let checks = soft(r, "ec2:DescribeInstanceStatus", notes)?.flatten();
        Ok(MonitoringView {
            detailed: f.monitoring.clone(),
            checks,
        })
    }

    /// Compute Optimizer recommendations for the instance and its volumes. Each part reports its
    /// own message: not opted in, no recommendation yet, or access denied.
    pub async fn recommendations(&self, instance_id: &str) -> Result<Recommendations, AppError> {
        let session = self.ctx.session().await?;
        let result = match self.recommend(&session, instance_id).await {
            Err(e) if e.kind == ErrorKind::CredentialError => {
                let session = self.ctx.refresh().await?;
                self.recommend(&session, instance_id).await
            }
            other => other,
        };
        let outcome = match &result {
            Ok(r) if r.opt_in_required => "Compute Optimizer not enabled".to_owned(),
            Ok(r) if r.instance.is_some() => "ok".to_owned(),
            Ok(_) => "no recommendation".to_owned(),
            Err(e) => format!("failed ({:?})", e.kind),
        };
        crate::applog::info(
            "instance-detail",
            &format!("{instance_id} Performance recommendations: {outcome}"),
        );
        result
    }

    async fn recommend(&self, s: &Session, id: &str) -> Result<Recommendations, AppError> {
        let scope = s.scope();
        let region = s.context.region.as_str();
        let account = &s.context.account_id;
        let mut out = Recommendations::default();
        let arn = instance_arn(region, account, id);
        match self.aws.get_instance_recommendation(&scope, &arn).await {
            Ok(Some(r)) => out.instance = Some(r),
            Ok(None) => {
                out.instance_note = Some(
                    "Compute Optimizer has no recommendation for this instance. It needs about 30 hours of metrics, and some instance types are not supported."
                        .to_owned(),
                );
            }
            Err(e) if is_opt_in(&e) => {
                out.opt_in_required = true;
                out.instance_note = Some(
                    "Compute Optimizer is not enabled for this account. Opt in from the Compute Optimizer console to get recommendations."
                        .to_owned(),
                );
            }
            Err(e) if e.kind == ErrorKind::AccessDenied => {
                out.instance_note = Some(denied_text(
                    "compute-optimizer:GetEC2InstanceRecommendations",
                ));
            }
            Err(e) => return Err(e),
        }
        if s.is_current() && !out.opt_in_required {
            self.volume_recommendations(s, id, &mut out).await?;
        }
        if s.is_current() {
            Ok(out)
        } else {
            Err(AppError::cancelled())
        }
    }

    async fn volume_recommendations(
        &self,
        s: &Session,
        id: &str,
        out: &mut Recommendations,
    ) -> Result<(), AppError> {
        let scope = s.scope();
        let mut notes = Vec::new();
        let volumes = soft(
            self.aws.describe_instance_volumes(&scope, id).await,
            "ec2:DescribeVolumes",
            &mut notes,
        )?
        .unwrap_or_default();
        if volumes.is_empty() {
            out.volumes_note = notes.into_iter().next();
            return Ok(());
        }
        let arns: Vec<String> = volumes
            .iter()
            .map(|v| volume_arn(s.context.region.as_str(), &s.context.account_id, &v.id))
            .collect();
        match self.aws.get_volume_recommendations(&scope, &arns).await {
            Ok(v) if v.is_empty() => {
                out.volumes_note = Some("No volume recommendation is available yet.".to_owned());
            }
            Ok(v) => out.volumes = v,
            Err(e) if is_opt_in(&e) => out.opt_in_required = true,
            Err(e) if e.kind == ErrorKind::AccessDenied => {
                out.volumes_note =
                    Some(denied_text("compute-optimizer:GetEBSVolumeRecommendations"));
            }
            Err(e) => return Err(e),
        }
        Ok(())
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
    type Svc = InstanceDetailService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
    const ID: &str = "i-0123456789abcdef0";
    async fn setup() -> (Svc, Arc<FakeAws>) {
        let aws = Arc::new(FakeAws::new(Identity {
            account_id: "123456789012".into(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".into(),
        }));
        aws.use_demo_instance_detail();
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
            clock.clone(),
            ContextPatterns::default(),
        ));
        ctx.select_context("dev", "eu-west-1").await.unwrap();
        (InstanceDetailService::new(ctx, aws.clone(), clock), aws)
    }
    #[tokio::test]
    async fn summary_comes_from_one_describe_instances_call() {
        let (svc, aws) = setup().await;
        let v = svc.section(ID, Section::Summary).await.unwrap();
        let f = v.summary.unwrap();
        assert_eq!(f.instance_type, "m5.large");
        assert_eq!(aws.detail_calls("describe_instance_facts"), 1);
        assert_eq!(aws.detail_calls("describe_image"), 0);
    }
    #[tokio::test]
    async fn a_deprecated_ami_is_flagged_and_a_deregistered_one_is_not_found() {
        let (svc, aws) = setup().await;
        let v = svc.section(ID, Section::Ami).await.unwrap().ami.unwrap();
        assert!(v.deprecated);
        assert!(!v.deregistered);
        aws.set_detail_image(None);
        let v = svc.section(ID, Section::Ami).await.unwrap().ami.unwrap();
        assert!(v.deregistered);
        assert!(v.ami.is_none());
    }
    #[tokio::test]
    async fn storage_lists_three_volumes_with_delete_on_termination() {
        let (svc, _) = setup().await;
        let s = svc
            .section(ID, Section::Storage)
            .await
            .unwrap()
            .storage
            .unwrap();
        assert_eq!(s.volumes.len(), 3);
        assert_eq!(s.volumes[0].delete_on_termination, Some(true));
        assert!(s.volumes.iter().any(|v| v.encrypted));
        assert_eq!(s.instance_store.len(), 1);
    }
    #[tokio::test]
    async fn security_reports_rules_and_a_denied_group_read_is_a_note() {
        let (svc, aws) = setup().await;
        let v = svc.section(ID, Section::Security).await.unwrap();
        let sec = v.security.unwrap();
        assert_eq!(sec.groups.len(), 1);
        assert!(!sec.groups[0].inbound.is_empty());
        assert_eq!(
            sec.encryption.as_deref(),
            Some("2 of 3 EBS volumes are encrypted")
        );
        aws.set_detail_error(
            "describe_security_groups",
            Some(AppError::access_denied("ec2:DescribeSecurityGroups", "no")),
        );
        let v = svc.section(ID, Section::Security).await.unwrap();
        assert!(v.security.unwrap().groups.is_empty());
        assert!(v.notes[0].contains("DescribeSecurityGroups"));
    }
    #[tokio::test]
    async fn a_refused_main_call_is_a_message_for_the_section() {
        let (svc, aws) = setup().await;
        aws.set_detail_error(
            "describe_instance_facts",
            Some(AppError::access_denied("ec2:DescribeInstances", "no")),
        );
        let v = svc.section(ID, Section::Network).await.unwrap();
        assert!(v.denied.unwrap().contains("DescribeInstances"));
        assert!(v.network.is_none());
    }
    #[tokio::test]
    async fn network_and_monitoring_sections() {
        let (svc, _) = setup().await;
        let n = svc
            .section(ID, Section::Network)
            .await
            .unwrap()
            .network
            .unwrap();
        assert_eq!(n.subnet.unwrap().cidr.as_deref(), Some("10.0.1.0/24"));
        assert_eq!(n.elastic_ips.len(), 1);
        assert_eq!(n.enis.len(), 1);
        let m = svc
            .section(ID, Section::Monitoring)
            .await
            .unwrap()
            .monitoring
            .unwrap();
        assert_eq!(m.checks.unwrap().instance_status, "ok");
    }
    #[tokio::test]
    async fn an_unknown_instance_is_not_found() {
        let (svc, _) = setup().await;
        let v = svc
            .section("i-00000000000000000", Section::Summary)
            .await
            .unwrap();
        assert!(v.not_found);
    }
    #[tokio::test]
    async fn recommendations_cover_found_not_opted_in_and_none() {
        let (svc, aws) = setup().await;
        let r = svc.recommendations(ID).await.unwrap();
        let i = r.instance.unwrap();
        assert_eq!(i.finding, "Overprovisioned");
        assert_eq!(i.options.len(), 3);
        assert_eq!(r.volumes.len(), 1);
        // No recommendation yet.
        aws.set_detail_recommendation(None);
        let r = svc.recommendations(ID).await.unwrap();
        assert!(r.instance.is_none());
        assert!(r.instance_note.unwrap().contains("30 hours"));
        // Not opted in: no volume call is made either.
        aws.set_detail_error(
            "get_instance_recommendation",
            Some(AppError::new(
                ErrorKind::Unsupported,
                "not enabled",
                "code=OptInRequiredException",
                true,
            )),
        );
        let before = aws.detail_calls("get_volume_recommendations");
        let r = svc.recommendations(ID).await.unwrap();
        assert!(r.opt_in_required);
        assert!(r.instance_note.unwrap().contains("not enabled"));
        assert_eq!(aws.detail_calls("get_volume_recommendations"), before);
    }
}
