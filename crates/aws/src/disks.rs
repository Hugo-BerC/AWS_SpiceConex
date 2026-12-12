//! Disk calls (M9, ADR-0016): `DescribeVolumes` (read client) and the two CloudWatch writes
//! `PutDashboard` and `DeleteDashboards`, which make one attempt and are never retried.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use core::domain::disk::{dashboard_name, is_volume_id, validate_instance_id, Volume};
use core::error::AppError;
use core::ports::Scope;

/// IAM actions of the disk module, for documentation. Not compared with `policies/` (owner
/// direction: no policy work in M9).
pub const DISK_ACTIONS: &[&str] = &[
    "ec2:DescribeVolumes",
    "cloudwatch:PutDashboard",
    "cloudwatch:DeleteDashboards",
];
const MAX_BODY: usize = 800_000;
const WRITE_ATTEMPTS: u32 = 1;

fn name_ok(name: &str) -> bool {
    name.strip_prefix("SpiceConex-")
        .is_some_and(|id| validate_instance_id(id).is_ok() && dashboard_name(id) == name)
}

impl SdkAws {
    pub(crate) async fn do_describe_volumes(
        &self,
        scope: &Scope<'_>,
        instance_id: &str,
    ) -> Result<Vec<Volume>, AppError> {
        validate_instance_id(instance_id)?;
        let client = aws_sdk_ec2::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_volumes()
                .filters(
                    aws_sdk_ec2::types::Filter::builder()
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
                let device = v
                    .attachments()
                    .iter()
                    .find(|a| a.instance_id() == Some(instance_id))
                    .and_then(|a| a.device())
                    .map(str::to_owned);
                out.push(Volume {
                    id: id.to_owned(),
                    device,
                    size_gib: u32::try_from(v.size().unwrap_or(0)).unwrap_or(0),
                    volume_type: v.volume_type().map_or("unknown", |t| t.as_str()).to_owned(),
                    iops: v.iops().and_then(|n| u32::try_from(n).ok()),
                    throughput_mibps: v.throughput().and_then(|n| u32::try_from(n).ok()),
                    state: v.state().map_or("unknown", |s| s.as_str()).to_owned(),
                });
            }
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= 200 {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_put_dashboard(
        &self,
        scope: &Scope<'_>,
        name: &str,
        body: &str,
    ) -> Result<(), AppError> {
        if !name_ok(name) || body.is_empty() || body.len() > MAX_BODY {
            return Err(AppError::validation("Invalid dashboard"));
        }
        let client =
            aws_sdk_cloudwatch::Client::new(&self.sdk_config_with_attempts(scope, WRITE_ATTEMPTS));
        client
            .put_dashboard()
            .dashboard_name(name)
            .dashboard_body(body)
            .send()
            .await
            .map_err(|e| map_sdk_error("cloudwatch:PutDashboard", &e))?;
        Ok(())
    }

    pub(crate) async fn do_delete_dashboard(
        &self,
        scope: &Scope<'_>,
        name: &str,
    ) -> Result<(), AppError> {
        if !name_ok(name) {
            return Err(AppError::validation("Invalid dashboard"));
        }
        let client =
            aws_sdk_cloudwatch::Client::new(&self.sdk_config_with_attempts(scope, WRITE_ATTEMPTS));
        client
            .delete_dashboards()
            .dashboard_names(name)
            .send()
            .await
            .map_err(|e| map_sdk_error("cloudwatch:DeleteDashboards", &e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::name_ok;

    #[test]
    fn only_spiceconex_instance_dashboards_are_touched() {
        assert!(name_ok("SpiceConex-i-0123456789abcdef0"));
        assert!(!name_ok("SpiceConex-i-0123456789abcdef0,other"));
        assert!(!name_ok("Other"));
        assert!(!name_ok("SpiceConex-"));
    }
}
