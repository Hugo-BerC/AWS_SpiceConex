//! One EC2 instance in detail (read-only): `DescribeInstances`, `DescribeImages`,
//! `DescribeVolumes`, `DescribeSecurityGroups`, `DescribeSubnets`, `DescribeAddresses` and
//! `DescribeInstanceStatus`, plus the Compute Optimizer recommendations. All with the read client.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_ec2 as ec2;
use aws_smithy_types::error::metadata::ProvideErrorMetadata;
use core::domain::disk::{is_volume_id, validate_instance_id};
use core::domain::instance_detail::{
    ports_text, protocol_text, AmiInfo, BlockMapping, Eni, InstanceFacts, InstanceRecommendation,
    RecOption, SecurityGroup, SgRule, StatusChecks, SubnetInfo, VolumeDetail, VolumeRecommendation,
    MAX_OPTIONS,
};
use core::error::{AppError, ErrorKind};
use core::ports::Scope;
use time::OffsetDateTime;

/// IAM actions of the instance detail and Compute Optimizer reads, for documentation only.
pub const INSTANCE_DETAIL_ACTIONS: &[&str] = &[
    "ec2:DescribeInstances",
    "ec2:DescribeImages",
    "ec2:DescribeVolumes",
    "ec2:DescribeSecurityGroups",
    "ec2:DescribeSubnets",
    "ec2:DescribeAddresses",
    "ec2:DescribeInstanceStatus",
    "compute-optimizer:GetEC2InstanceRecommendations",
    "compute-optimizer:GetEBSVolumeRecommendations",
];
const MAX_ITEMS: usize = 200;

fn opt_str<T: AsRef<str>>(v: Option<T>) -> Option<String> {
    v.map(|s| s.as_ref().to_owned()).filter(|s| !s.is_empty())
}
fn facts_from(i: &ec2::types::Instance) -> InstanceFacts {
    let imds = i.metadata_options();
    InstanceFacts {
        id: i.instance_id().unwrap_or_default().to_owned(),
        state: i
            .state()
            .and_then(|s| s.name())
            .map_or_else(|| "unknown".to_owned(), |n| n.as_str().to_owned()),
        instance_type: i
            .instance_type()
            .map_or_else(String::new, |t| t.as_str().to_owned()),
        platform_details: opt_str(i.platform_details()),
        architecture: i.architecture().map(|a| a.as_str().to_owned()),
        launch_time: i.launch_time().map(|t| t.secs()),
        availability_zone: opt_str(i.placement().and_then(|p| p.availability_zone())),
        tenancy: i
            .placement()
            .and_then(|p| p.tenancy())
            .map(|t| t.as_str().to_owned()),
        image_id: opt_str(i.image_id()),
        key_name: opt_str(i.key_name()),
        ebs_optimized: i.ebs_optimized().unwrap_or(false),
        tags: i
            .tags()
            .iter()
            .filter_map(|t| {
                Some((
                    t.key()?.to_owned(),
                    t.value().unwrap_or_default().to_owned(),
                ))
            })
            .collect(),
        root_device_name: opt_str(i.root_device_name()),
        block_devices: i
            .block_device_mappings()
            .iter()
            .filter_map(|m| {
                let ebs = m.ebs()?;
                Some(BlockMapping {
                    device: m.device_name().unwrap_or_default().to_owned(),
                    volume_id: ebs.volume_id()?.to_owned(),
                    delete_on_termination: ebs.delete_on_termination(),
                })
            })
            .collect(),
        instance_profile_arn: opt_str(i.iam_instance_profile().and_then(|p| p.arn())),
        security_groups: i
            .security_groups()
            .iter()
            .filter_map(|g| {
                Some((
                    g.group_id()?.to_owned(),
                    g.group_name().unwrap_or_default().to_owned(),
                ))
            })
            .collect(),
        imds_tokens: imds
            .and_then(|m| m.http_tokens())
            .map(|t| t.as_str().to_owned()),
        imds_hop_limit: imds
            .and_then(|m| m.http_put_response_hop_limit())
            .and_then(|n| u32::try_from(n).ok()),
        imds_endpoint: imds
            .and_then(|m| m.http_endpoint())
            .map(|e| e.as_str().to_owned()),
        vpc_id: opt_str(i.vpc_id()),
        subnet_id: opt_str(i.subnet_id()),
        private_ip: opt_str(i.private_ip_address()),
        private_dns: opt_str(i.private_dns_name()),
        public_ip: opt_str(i.public_ip_address()),
        public_dns: opt_str(i.public_dns_name()),
        source_dest_check: i.source_dest_check(),
        enis: i
            .network_interfaces()
            .iter()
            .map(|n| Eni {
                id: n.network_interface_id().unwrap_or_default().to_owned(),
                description: opt_str(n.description()),
                subnet_id: opt_str(n.subnet_id()),
                private_ips: n
                    .private_ip_addresses()
                    .iter()
                    .filter_map(|p| p.private_ip_address().map(str::to_owned))
                    .collect(),
                public_ip: opt_str(n.association().and_then(|a| a.public_ip())),
                security_groups: n
                    .groups()
                    .iter()
                    .filter_map(|g| g.group_id().map(str::to_owned))
                    .collect(),
                device_index: n
                    .attachment()
                    .and_then(|a| a.device_index())
                    .and_then(|d| u32::try_from(d).ok())
                    .unwrap_or(0),
                status: n.status().map(|s| s.as_str().to_owned()),
            })
            .collect(),
        monitoring: i
            .monitoring()
            .and_then(|m| m.state())
            .map(|s| s.as_str().to_owned()),
    }
}
fn rule_from(p: &ec2::types::IpPermission) -> SgRule {
    let proto = p.ip_protocol().unwrap_or("-1");
    let mut sources: Vec<String> = Vec::new();
    let mut description: Option<String> = None;
    for r in p.ip_ranges() {
        if let Some(c) = r.cidr_ip() {
            sources.push(c.to_owned());
        }
        description = description.or_else(|| opt_str(r.description()));
    }
    for r in p.ipv6_ranges() {
        if let Some(c) = r.cidr_ipv6() {
            sources.push(c.to_owned());
        }
        description = description.or_else(|| opt_str(r.description()));
    }
    for g in p.user_id_group_pairs() {
        if let Some(id) = g.group_id() {
            sources.push(id.to_owned());
        }
        description = description.or_else(|| opt_str(g.description()));
    }
    for l in p.prefix_list_ids() {
        if let Some(id) = l.prefix_list_id() {
            sources.push(id.to_owned());
        }
    }
    SgRule {
        protocol: protocol_text(proto),
        ports: ports_text(proto, p.from_port(), p.to_port()),
        sources,
        description,
    }
}
fn group_from(g: &ec2::types::SecurityGroup) -> Option<SecurityGroup> {
    Some(SecurityGroup {
        id: g.group_id()?.to_owned(),
        name: g.group_name().unwrap_or_default().to_owned(),
        description: opt_str(g.description()),
        inbound: g.ip_permissions().iter().map(rule_from).collect(),
        outbound: g.ip_permissions_egress().iter().map(rule_from).collect(),
    })
}
fn iso(d: &aws_smithy_types::DateTime) -> Option<String> {
    d.fmt(aws_smithy_types::date_time::Format::DateTime).ok()
}

impl SdkAws {
    pub(crate) async fn do_describe_instance_facts(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Option<InstanceFacts>, AppError> {
        validate_instance_id(instance_id)?;
        let client = ec2::Client::new(&self.sdk_config(scope));
        match client
            .describe_instances()
            .instance_ids(instance_id)
            .send()
            .await
        {
            Ok(out) => Ok(out
                .reservations()
                .iter()
                .flat_map(|r| r.instances())
                .next()
                .map(facts_from)),
            Err(e) if ProvideErrorMetadata::code(&e) == Some("InvalidInstanceID.NotFound") => {
                Ok(None)
            }
            Err(e) => Err(map_sdk_error("ec2:DescribeInstances", &e)),
        }
    }

    pub(crate) async fn do_describe_image(
        &self,
        scope: &Scope<'_>,
        image_id: &str,
    ) -> Result<Option<AmiInfo>, AppError> {
        if !image_id.starts_with("ami-")
            || image_id.len() > 30
            || !image_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(AppError::validation("Invalid image ID"));
        }
        let client = ec2::Client::new(&self.sdk_config(scope));
        let out = match client.describe_images().image_ids(image_id).send().await {
            Ok(o) => o,
            Err(e) if ProvideErrorMetadata::code(&e) == Some("InvalidAMIID.NotFound") => {
                return Ok(None)
            }
            Err(e) => return Err(map_sdk_error("ec2:DescribeImages", &e)),
        };
        Ok(out.images().first().map(|i| AmiInfo {
            image_id: i.image_id().unwrap_or(image_id).to_owned(),
            name: opt_str(i.name()),
            description: opt_str(i.description()),
            owner_id: opt_str(i.owner_id()),
            owner_alias: opt_str(i.image_owner_alias()),
            created: opt_str(i.creation_date()),
            platform_details: opt_str(i.platform_details()),
            architecture: i.architecture().map(|a| a.as_str().to_owned()),
            state: i.state().map(|s| s.as_str().to_owned()),
            deprecation_time: i.deprecation_time().and_then(|t| {
                OffsetDateTime::parse(t, &time::format_description::well_known::Rfc3339).ok()
            }),
            public: i.public().unwrap_or(false),
            instance_store: i
                .block_device_mappings()
                .iter()
                .filter_map(|m| {
                    let v = m.virtual_name()?;
                    Some(format!("{} ({v})", m.device_name().unwrap_or_default()))
                })
                .collect(),
        }))
    }

    pub(crate) async fn do_describe_instance_volumes(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<VolumeDetail>, AppError> {
        validate_instance_id(instance_id)?;
        let client = ec2::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_volumes()
                .filters(
                    ec2::types::Filter::builder()
                        .name("attachment.instance-id")
                        .values(instance_id)
                        .build(),
                )
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("ec2:DescribeVolumes", &e))?;
            for v in page.volumes() {
                let Some(id) = v.volume_id().filter(|i| is_volume_id(i)) else {
                    continue;
                };
                out.push(VolumeDetail {
                    id: id.to_owned(),
                    device: v
                        .attachments()
                        .iter()
                        .find(|a| a.instance_id() == Some(instance_id))
                        .and_then(|a| a.device())
                        .map(str::to_owned),
                    size_gib: u32::try_from(v.size().unwrap_or(0)).unwrap_or(0),
                    volume_type: v.volume_type().map_or("unknown", |t| t.as_str()).to_owned(),
                    iops: v.iops().and_then(|n| u32::try_from(n).ok()),
                    throughput_mibps: v.throughput().and_then(|n| u32::try_from(n).ok()),
                    encrypted: v.encrypted().unwrap_or(false),
                    kms_key_id: opt_str(v.kms_key_id()),
                    delete_on_termination: None,
                    state: v.state().map_or("unknown", |s| s.as_str()).to_owned(),
                });
            }
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_security_groups(
        &self,
        scope: &Scope<'_>,
        group_ids: &[String],
    ) -> Result<Vec<SecurityGroup>, AppError> {
        if group_ids.is_empty() || group_ids.len() > 50 {
            return Err(AppError::validation("Invalid security group list"));
        }
        let client = ec2::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_security_groups()
                .set_group_ids(Some(group_ids.to_vec()))
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("ec2:DescribeSecurityGroups", &e))?;
            out.extend(page.security_groups().iter().filter_map(group_from));
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_subnets(
        &self,
        scope: &Scope<'_>,
        subnet_ids: &[String],
    ) -> Result<Vec<SubnetInfo>, AppError> {
        if subnet_ids.is_empty() || subnet_ids.len() > 50 {
            return Err(AppError::validation("Invalid subnet list"));
        }
        let client = ec2::Client::new(&self.sdk_config(scope));
        let page = client
            .describe_subnets()
            .set_subnet_ids(Some(subnet_ids.to_vec()))
            .send()
            .await
            .map_err(|e| map_sdk_error("ec2:DescribeSubnets", &e))?;
        Ok(page
            .subnets()
            .iter()
            .filter_map(|s| {
                Some(SubnetInfo {
                    id: s.subnet_id()?.to_owned(),
                    cidr: opt_str(s.cidr_block()),
                    availability_zone: opt_str(s.availability_zone()),
                })
            })
            .collect())
    }

    pub(crate) async fn do_describe_instance_addresses(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<String>, AppError> {
        validate_instance_id(instance_id)?;
        let client = ec2::Client::new(&self.sdk_config(scope));
        let out = client
            .describe_addresses()
            .filters(
                ec2::types::Filter::builder()
                    .name("instance-id")
                    .values(instance_id)
                    .build(),
            )
            .send()
            .await
            .map_err(|e| map_sdk_error("ec2:DescribeAddresses", &e))?;
        Ok(out
            .addresses()
            .iter()
            .filter_map(|a| a.public_ip().map(str::to_owned))
            .collect())
    }

    pub(crate) async fn do_describe_instance_status(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Option<StatusChecks>, AppError> {
        validate_instance_id(instance_id)?;
        let client = ec2::Client::new(&self.sdk_config(scope));
        let out = client
            .describe_instance_status()
            .instance_ids(instance_id)
            .include_all_instances(true)
            .send()
            .await
            .map_err(|e| map_sdk_error("ec2:DescribeInstanceStatus", &e))?;
        Ok(out.instance_statuses().first().map(|s| StatusChecks {
            instance_status: s
                .instance_status()
                .and_then(|x| x.status())
                .map_or_else(|| "not-applicable".to_owned(), |x| x.as_str().to_owned()),
            system_status: s
                .system_status()
                .and_then(|x| x.status())
                .map_or_else(|| "not-applicable".to_owned(), |x| x.as_str().to_owned()),
            events: s
                .events()
                .iter()
                .map(|e| {
                    format!(
                        "{}: {}",
                        e.code().map_or("event", |c| c.as_str()),
                        e.description().unwrap_or_default()
                    )
                })
                .collect(),
        }))
    }

    pub(crate) async fn do_get_instance_recommendation(
        &self,
        scope: &Scope<'_>,
        instance_arn: &str,
    ) -> Result<Option<InstanceRecommendation>, AppError> {
        use aws_sdk_computeoptimizer as co;
        let client = co::Client::new(&self.sdk_config(scope));
        let out = client
            .get_ec2_instance_recommendations()
            .instance_arns(instance_arn)
            .send()
            .await
            .map_err(|e| {
                map_optimizer_error("compute-optimizer:GetEC2InstanceRecommendations", &e)
            })?;
        Ok(out.instance_recommendations().first().map(|r| {
            let util = |m: &[co::types::UtilizationMetric]| -> Vec<String> {
                m.iter()
                    .filter_map(|u| {
                        Some(format!(
                            "{} {} {:.1}%",
                            u.name()?.as_str(),
                            u.statistic()?.as_str(),
                            u.value()
                        ))
                    })
                    .collect()
            };
            InstanceRecommendation {
                finding: r
                    .finding()
                    .map_or_else(|| "Unavailable".to_owned(), |f| f.as_str().to_owned()),
                reasons: r
                    .finding_reason_codes()
                    .iter()
                    .map(|c| c.as_str().to_owned())
                    .collect(),
                current_type: r.current_instance_type().unwrap_or_default().to_owned(),
                utilization: util(r.utilization_metrics()),
                lookback_days: Some(r.look_back_period_in_days()),
                last_refresh: r.last_refresh_timestamp().and_then(iso),
                options: r
                    .recommendation_options()
                    .iter()
                    .take(MAX_OPTIONS)
                    .map(|o| {
                        let savings = o.savings_opportunity();
                        RecOption {
                            rank: u32::try_from(o.rank()).unwrap_or(0),
                            instance_type: o.instance_type().unwrap_or_default().to_owned(),
                            performance_risk: Some(o.performance_risk()),
                            projected: util(o.projected_utilization_metrics()),
                            savings_percent: savings.map(|s| s.savings_opportunity_percentage()),
                            savings_monthly: savings
                                .and_then(|s| s.estimated_monthly_savings())
                                .map(|m| m.value()),
                            savings_currency: savings
                                .and_then(|s| s.estimated_monthly_savings())
                                .and_then(|m| m.currency())
                                .map(|c| c.as_str().to_owned()),
                        }
                    })
                    .collect(),
            }
        }))
    }

    pub(crate) async fn do_get_volume_recommendations(
        &self,
        scope: &Scope<'_>,
        volume_arns: &[String],
    ) -> Result<Vec<VolumeRecommendation>, AppError> {
        use aws_sdk_computeoptimizer as co;
        if volume_arns.is_empty() || volume_arns.len() > 100 {
            return Err(AppError::validation("Invalid volume list"));
        }
        let client = co::Client::new(&self.sdk_config(scope));
        let out = client
            .get_ebs_volume_recommendations()
            .set_volume_arns(Some(volume_arns.to_vec()))
            .send()
            .await
            .map_err(|e| {
                map_optimizer_error("compute-optimizer:GetEBSVolumeRecommendations", &e)
            })?;
        let cfg = |c: Option<&co::types::VolumeConfiguration>| -> String {
            c.map_or_else(String::new, |c| {
                format!(
                    "{}, {} GiB, {} IOPS, {} MiB/s",
                    c.volume_type().unwrap_or("?"),
                    c.volume_size(),
                    c.volume_baseline_iops(),
                    c.volume_baseline_throughput()
                )
            })
        };
        Ok(out
            .volume_recommendations()
            .iter()
            .filter_map(|r| {
                let id = r.volume_arn()?.rsplit('/').next()?.to_owned();
                Some(VolumeRecommendation {
                    volume_id: id,
                    finding: r
                        .finding()
                        .map_or_else(|| "Unavailable".to_owned(), |f| f.as_str().to_owned()),
                    current: cfg(r.current_configuration()),
                    options: r
                        .volume_recommendation_options()
                        .iter()
                        .take(MAX_OPTIONS)
                        .map(|o| {
                            format!(
                                "{} (performance risk: {:.1})",
                                cfg(o.configuration()),
                                o.performance_risk()
                            )
                        })
                        .collect(),
                    last_refresh: r.last_refresh_timestamp().and_then(iso),
                })
            })
            .collect())
    }
}

/// Compute Optimizer errors: an account that has not opted in is `Unsupported` with the code in
/// the detail, so the service can say so. Everything else goes through `map_sdk_error`.
fn map_optimizer_error<E, R>(
    action: &str,
    err: &aws_smithy_runtime_api::client::result::SdkError<E, R>,
) -> AppError
where
    E: std::error::Error + ProvideErrorMetadata + Send + Sync + 'static,
    R: std::fmt::Debug,
{
    if ProvideErrorMetadata::code(err) == Some("OptInRequiredException") {
        return AppError::new(
            ErrorKind::Unsupported,
            "Compute Optimizer is not enabled for this account",
            "code=OptInRequiredException",
            true,
        );
    }
    map_sdk_error(action, err)
}
