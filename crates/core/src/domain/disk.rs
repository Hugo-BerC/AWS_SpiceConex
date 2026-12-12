//! Disks of an instance and the CloudWatch dashboard built from them (M9, B79, ADR-0016).
//! Pure code: the dashboard body is JSON text made here, the adapter only sends it.
use crate::domain::region::Region;
use crate::domain::validate::validate_node_id;
use crate::error::AppError;
use serde_json::{json, Value};

/// Dashboards hold at most 500 widgets and two are used per volume, so 40 volumes is far inside.
pub const MAX_VOLUMES: usize = 40;
/// One period of the dashboard series, in seconds.
pub const PERIOD_SECONDS: u32 = 60;
const BYTES_PER_MIB: u32 = 1_048_576;
const WIDGET_HEIGHT: u32 = 6;
const WIDGET_WIDTH: u32 = 12;

/// One EBS volume attached to an instance, as `DescribeVolumes` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub id: String,
    /// Device name of the attachment to the instance, for example `/dev/xvda`.
    pub device: Option<String>,
    pub size_gib: u32,
    /// `gp3`, `io2` and so on, as AWS spells it.
    pub volume_type: String,
    /// Provisioned IOPS. Present for gp3 and io1/io2 (and gp2 as the service reports it).
    pub iops: Option<u32>,
    /// Provisioned throughput in MiB/s. Present for gp3 only.
    pub throughput_mibps: Option<u32>,
    pub state: String,
}

/// An instance ID of the form `i-` plus 8 or 17 hex characters. Hybrid `mi-` nodes have no EBS.
pub fn validate_instance_id(id: &str) -> Result<(), AppError> {
    validate_node_id(id)?;
    if id.starts_with("i-") {
        Ok(())
    } else {
        Err(AppError::validation(
            "Disks are only available for EC2 instances",
        ))
    }
}

/// A volume ID: `vol-` plus 8 or 17 hex characters.
pub fn is_volume_id(id: &str) -> bool {
    id.strip_prefix("vol-").is_some_and(|h| {
        (h.len() == 8 || h.len() == 17) && h.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

pub fn dashboard_name(instance_id: &str) -> String {
    format!("SpiceConex-{instance_id}")
}

/// Console link to a dashboard. The domain follows the partition of the region.
pub fn console_url(region: &Region, name: &str) -> String {
    let r = region.as_str();
    let host = if r.starts_with("cn-") {
        format!("{r}.console.amazonaws.cn")
    } else if r.starts_with("us-gov-") {
        format!("{r}.console.amazonaws-us-gov.com")
    } else {
        format!("{r}.console.aws.amazon.com")
    };
    format!("https://{host}/cloudwatch/home?region={r}#dashboards:name={name}")
}

fn metric(name: &str, volume: &str, id: &str) -> Value {
    json!(["AWS/EBS", name, "VolumeId", volume, {"id": id, "visible": false}])
}

fn expression(expr: &str, label: &str, id: &str) -> Value {
    json!([{"expression": expr, "label": label, "id": id}])
}

fn title(v: &Volume, what: &str) -> String {
    match &v.device {
        Some(d) => format!("{} ({d}) {what}", v.id),
        None => format!("{} {what}", v.id),
    }
}

fn widget(
    row: u32,
    col: u32,
    title: String,
    region: &str,
    series: Vec<Value>,
    unit: &str,
    reference: Option<(&str, u32)>,
) -> Value {
    let mut props = json!({
        "title": title,
        "region": region,
        "view": "timeSeries",
        "stacked": false,
        "stat": "Sum",
        "period": PERIOD_SECONDS,
        "yAxis": {"left": {"min": 0, "label": unit}},
        "metrics": series,
    });
    if let Some((label, value)) = reference {
        props["annotations"] = json!({"horizontal": [{"label": label, "value": value}]});
    }
    json!({
        "type": "metric",
        "x": col * WIDGET_WIDTH,
        "y": row * WIDGET_HEIGHT,
        "width": WIDGET_WIDTH,
        "height": WIDGET_HEIGHT,
        "properties": props,
    })
}

/// The dashboard body for the volumes of one instance: per volume, one widget with read and
/// write IOPS and one with read and write throughput in MiB/s. Counts and bytes are Sums over the
/// period, divided by the period length (`PERIOD()`), so the lines are per second.
pub fn dashboard_body(region: &Region, volumes: &[Volume]) -> Result<String, AppError> {
    if volumes.is_empty() {
        return Err(AppError::validation("This instance has no EBS volumes"));
    }
    if volumes.len() > MAX_VOLUMES {
        return Err(AppError::validation("Too many volumes for one dashboard"));
    }
    let mut widgets = Vec::new();
    for (i, v) in volumes.iter().enumerate() {
        if !is_volume_id(&v.id) {
            return Err(AppError::validation("Invalid volume ID"));
        }
        let row = u32::try_from(i).unwrap_or(0);
        let r = region.as_str();
        widgets.push(widget(
            row,
            0,
            title(v, "IOPS"),
            r,
            vec![
                expression("m1/PERIOD(m1)", "Read IOPS", "e1"),
                expression("m2/PERIOD(m2)", "Write IOPS", "e2"),
                metric("VolumeReadOps", &v.id, "m1"),
                metric("VolumeWriteOps", &v.id, "m2"),
            ],
            "IOPS",
            v.iops.map(|n| ("Provisioned IOPS", n)),
        ));
        let div = BYTES_PER_MIB;
        widgets.push(widget(
            row,
            1,
            title(v, "throughput (MiB/s)"),
            r,
            vec![
                expression(&format!("m3/PERIOD(m3)/{div}"), "Read MiB/s", "e3"),
                expression(&format!("m4/PERIOD(m4)/{div}"), "Write MiB/s", "e4"),
                metric("VolumeReadBytes", &v.id, "m3"),
                metric("VolumeWriteBytes", &v.id, "m4"),
            ],
            "MiB/s",
            v.throughput_mibps.map(|n| ("Provisioned MiB/s", n)),
        ));
    }
    serde_json::to_string(&json!({"widgets": widgets}))
        .map_err(|_| AppError::internal("Could not build the dashboard"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn vol(id: &str, iops: Option<u32>, tp: Option<u32>) -> Volume {
        Volume {
            id: id.to_owned(),
            device: Some("/dev/xvda".to_owned()),
            size_gib: 100,
            volume_type: "gp3".to_owned(),
            iops,
            throughput_mibps: tp,
            state: "in-use".to_owned(),
        }
    }

    fn region() -> Region {
        Region::parse("eu-west-1").unwrap()
    }

    #[test]
    fn instance_ids_must_be_ec2() {
        assert!(validate_instance_id("i-0123456789abcdef0").is_ok());
        assert!(validate_instance_id("mi-0123456789abcdef0").is_err());
        assert!(validate_instance_id("bad").is_err());
    }

    #[test]
    fn name_and_link() {
        assert_eq!(
            dashboard_name("i-0123456789abcdef0"),
            "SpiceConex-i-0123456789abcdef0"
        );
        let u = console_url(&region(), "SpiceConex-i-1");
        assert_eq!(
            u,
            "https://eu-west-1.console.aws.amazon.com/cloudwatch/home?region=eu-west-1#dashboards:name=SpiceConex-i-1"
        );
        let cn = Region::parse("cn-north-1").unwrap();
        assert!(console_url(&cn, "x").contains("console.amazonaws.cn"));
    }

    #[test]
    fn body_has_two_widgets_per_volume_with_reference_lines() {
        let vols = [
            vol("vol-0123456789abcdef0", Some(3000), Some(125)),
            vol("vol-0123456789abcdef1", None, None),
        ];
        let body = dashboard_body(&region(), &vols).unwrap();
        let v: Value = serde_json::from_str(&body).unwrap();
        let w = v["widgets"].as_array().unwrap();
        assert_eq!(w.len(), 4);
        assert_eq!(w[0]["properties"]["period"], 60);
        assert_eq!(
            w[0]["properties"]["annotations"]["horizontal"][0]["value"],
            3000
        );
        assert_eq!(
            w[1]["properties"]["annotations"]["horizontal"][0]["value"],
            125
        );
        assert!(w[2]["properties"].get("annotations").is_none());
        assert!(body.contains("m3/PERIOD(m3)/1048576"));
        assert!(body.contains("VolumeReadBytes"));
        assert_eq!(w[3]["y"], 6);
    }

    #[test]
    fn body_rejects_no_volumes_and_bad_ids() {
        assert!(dashboard_body(&region(), &[]).is_err());
        assert!(dashboard_body(&region(), &[vol("vol-zz", None, None)]).is_err());
    }
}
