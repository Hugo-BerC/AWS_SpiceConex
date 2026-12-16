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

/// A volume of the region, as the EBS page lists it (`DescribeVolumes` without a filter).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionVolume {
    pub volume: Volume,
    /// The `Name` tag.
    pub name: Option<String>,
    pub availability_zone: String,
    pub encrypted: bool,
    /// Instances the volume is attached to (more than one with Multi-Attach).
    pub instance_ids: Vec<String>,
    pub created: Option<String>,
}

impl RegionVolume {
    pub fn attached(&self) -> bool {
        !self.instance_ids.is_empty()
    }
    /// Why the volume needs a look: `error` or `impaired` state, unattached (it is paid for),
    /// gp2 (gp3 gives a 3,000 IOPS baseline at a lower price), not encrypted. Fixed texts.
    pub fn problems(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        match self.volume.state.as_str() {
            "error" => out.push("State is error"),
            "impaired" => out.push("State is impaired"),
            _ => {}
        }
        if !self.attached() && self.volume.state == "available" {
            out.push("Not attached: you still pay for it");
        }
        if self.volume.volume_type == "gp2" {
            out.push("gp2: consider gp3 (3,000 IOPS and 125 MiB/s baseline, lower price per GiB)");
        }
        if !self.encrypted {
            out.push("Not encrypted");
        }
        out
    }
}

/// Volumes on one dashboard of the EBS page, at most.
pub const MAX_DASHBOARD_VOLUMES: usize = 20;

/// Name of the dashboard of a volume selection: `SpiceConex-EBS-<first id>` and, for more than
/// one volume, `-and-<n>-more`. The ids are sorted so the same selection keeps its name.
pub fn volume_dashboard_name(volume_ids: &[String]) -> Result<String, AppError> {
    let mut ids: Vec<&String> = volume_ids.iter().collect();
    ids.sort();
    ids.dedup();
    let first = ids
        .first()
        .ok_or_else(|| AppError::validation("Select at least one volume"))?;
    if ids.len() > MAX_DASHBOARD_VOLUMES {
        return Err(AppError::validation("Select at most 20 volumes"));
    }
    if !ids.iter().all(|i| is_volume_id(i)) {
        return Err(AppError::validation("Invalid volume ID"));
    }
    Ok(if ids.len() == 1 {
        format!("SpiceConex-EBS-{first}")
    } else {
        format!("SpiceConex-EBS-{first}-and-{}-more", ids.len() - 1)
    })
}

/// Words a bulk dashboard name can carry besides an instance ID: the filter the volumes came from.
pub const BULK_LABELS: [&str; 6] = [
    "selection",
    "all",
    "attached",
    "unattached",
    "gp2",
    "problems",
];
/// Parts of one bulk selection, at most (20 volumes each).
pub const MAX_BULK_PARTS: u32 = 99;
fn bulk_label_ok(label: &str) -> bool {
    BULK_LABELS.contains(&label) || (label.starts_with("i-") && validate_instance_id(label).is_ok())
}
/// Name of one dashboard of a bulk selection: `SpiceConex-EBS-<instance or filter>-<n>`. The label
/// is an instance ID or one of `BULK_LABELS`, `n` counts the parts from 1.
pub fn bulk_dashboard_name(label: &str, part: u32) -> Result<String, AppError> {
    if !bulk_label_ok(label) {
        return Err(AppError::validation("Invalid dashboard label"));
    }
    if !(1..=MAX_BULK_PARTS).contains(&part) {
        return Err(AppError::validation("Invalid dashboard part"));
    }
    Ok(format!("SpiceConex-EBS-{label}-{part}"))
}
/// True for a name `bulk_dashboard_name` can produce.
fn is_bulk_dashboard_name(name: &str) -> bool {
    name.strip_prefix("SpiceConex-EBS-")
        .and_then(|rest| rest.rsplit_once('-'))
        .is_some_and(|(label, n)| {
            bulk_label_ok(label)
                && n.parse::<u32>()
                    .is_ok_and(|n| (1..=MAX_BULK_PARTS).contains(&n))
                && bulk_dashboard_name(label, n.parse().unwrap_or(0)).is_ok_and(|b| b == name)
        })
}
/// True for a name `volume_dashboard_name` or `bulk_dashboard_name` can produce.
pub fn is_volume_dashboard_name(name: &str) -> bool {
    is_bulk_dashboard_name(name) || is_selection_dashboard_name(name)
}
fn is_selection_dashboard_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("SpiceConex-EBS-") else {
        return false;
    };
    let (id, tail) = rest.find("-and-").map_or((rest, ""), |i| rest.split_at(i));
    is_volume_id(id)
        && (tail.is_empty()
            || tail
                .strip_prefix("-and-")
                .and_then(|t| t.strip_suffix("-more"))
                .is_some_and(|n| {
                    n.parse::<usize>()
                        .is_ok_and(|n| (1..MAX_DASHBOARD_VOLUMES).contains(&n))
                }))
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
/// A metric drawn as it is, with its own statistic.
fn shown(name: &str, volume: &str, label: &str, stat: &str) -> Value {
    json!(["AWS/EBS", name, "VolumeId", volume, {"label": label, "stat": stat}])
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
/// The metric that shows how close a volume type is to its limits: the burst balance of the
/// credit-based types, the throughput percentage of Provisioned IOPS volumes. gp3 has neither.
fn limit_metric(volume_type: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match volume_type {
        "gp2" | "st1" | "sc1" => Some(("BurstBalance", "Burst balance", "Percent")),
        "io1" | "io2" => Some((
            "VolumeThroughputPercentage",
            "Throughput percentage of provisioned",
            "Percent",
        )),
        _ => None,
    }
}
/// The widget titles of a volume selection (no instance), for the preview before it is created.
pub fn volume_widget_titles(region: &Region, volumes: &[Volume]) -> Result<Vec<String>, AppError> {
    let body = volume_dashboard_body(region, volumes)?;
    let v: Value = serde_json::from_str(&body)
        .map_err(|_| AppError::internal("Could not build the dashboard"))?;
    Ok(v["widgets"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|x| x["properties"]["title"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default())
}
/// The dashboard body for the volumes of one instance. Per volume: IOPS (read, write and the
/// average while the volume was active), throughput in MiB/s (same), queue length with idle time,
/// and for burst or provisioned-IOPS types the burst balance or throughput percentage. One last
/// widget searches the CloudWatch agent's `disk_used_percent` of the instance and stays empty when
/// the agent is not installed. Counts and bytes are Sums over the period, divided by the period
/// length (`PERIOD()`), so the lines are per second.
pub fn dashboard_body(
    region: &Region,
    instance_id: &str,
    volumes: &[Volume],
) -> Result<String, AppError> {
    validate_instance_id(instance_id)?;
    body_for(region, Some(instance_id), volumes)
}

/// The same widgets for a selection of volumes of the EBS page. Without one instance there is no
/// CloudWatch agent widget.
pub fn volume_dashboard_body(region: &Region, volumes: &[Volume]) -> Result<String, AppError> {
    if volumes.len() > MAX_DASHBOARD_VOLUMES {
        return Err(AppError::validation("Select at most 20 volumes"));
    }
    body_for(region, None, volumes)
}

fn body_for(
    region: &Region,
    instance_id: Option<&str>,
    volumes: &[Volume],
) -> Result<String, AppError> {
    if volumes.is_empty() {
        return Err(AppError::validation("This instance has no EBS volumes"));
    }
    if volumes.len() > MAX_VOLUMES {
        return Err(AppError::validation("Too many volumes for one dashboard"));
    }
    let r = region.as_str();
    let div = BYTES_PER_MIB;
    let mut widgets = Vec::new();
    for (i, v) in volumes.iter().enumerate() {
        if !is_volume_id(&v.id) {
            return Err(AppError::validation("Invalid volume ID"));
        }
        let row = u32::try_from(i).unwrap_or(0).saturating_mul(2);
        widgets.push(widget(
            row,
            0,
            title(v, "IOPS"),
            r,
            vec![
                expression("m1/PERIOD(m1)", "Read IOPS", "e1"),
                expression("m2/PERIOD(m2)", "Write IOPS", "e2"),
                expression("(m1+m2)/(PERIOD(m1)-m5)", "IOPS while active", "e5"),
                metric("VolumeReadOps", &v.id, "m1"),
                metric("VolumeWriteOps", &v.id, "m2"),
                metric("VolumeIdleTime", &v.id, "m5"),
            ],
            "IOPS",
            v.iops.map(|n| ("Provisioned IOPS", n)),
        ));
        widgets.push(widget(
            row,
            1,
            title(v, "throughput (MiB/s)"),
            r,
            vec![
                expression(&format!("m3/PERIOD(m3)/{div}"), "Read MiB/s", "e3"),
                expression(&format!("m4/PERIOD(m4)/{div}"), "Write MiB/s", "e4"),
                expression(
                    &format!("(m3+m4)/(PERIOD(m3)-m6)/{div}"),
                    "MiB/s while active",
                    "e6",
                ),
                metric("VolumeReadBytes", &v.id, "m3"),
                metric("VolumeWriteBytes", &v.id, "m4"),
                metric("VolumeIdleTime", &v.id, "m6"),
            ],
            "MiB/s",
            v.throughput_mibps.map(|n| ("Provisioned MiB/s", n)),
        ));
        widgets.push(widget(
            row + 1,
            0,
            title(v, "queue length and idle time"),
            r,
            vec![
                shown("VolumeQueueLength", &v.id, "Queue length", "Average"),
                shown("VolumeIdleTime", &v.id, "Idle seconds", "Sum"),
            ],
            "Count / seconds",
            None,
        ));
        if let Some((name, label, unit)) = limit_metric(&v.volume_type) {
            widgets.push(widget(
                row + 1,
                1,
                title(v, label),
                r,
                vec![shown(name, &v.id, label, "Average")],
                unit,
                None,
            ));
        }
    }
    let Some(instance_id) = instance_id else {
        return serde_json::to_string(&json!({"widgets": widgets}))
            .map_err(|_| AppError::internal("Could not build the dashboard"));
    };
    let last = u32::try_from(volumes.len()).unwrap_or(0).saturating_mul(2);
    let search = format!(
        "SEARCH('{{CWAgent,InstanceId,device,fstype,path}} InstanceId=\"{instance_id}\" MetricName=\"disk_used_percent\"', 'Average', 300)"
    );
    widgets.push(widget(
        last,
        0,
        format!("{instance_id} filesystem used % (CloudWatch agent, empty if not installed)"),
        r,
        vec![expression(&search, "", "e9")],
        "Percent",
        None,
    ));
    serde_json::to_string(&json!({"widgets": widgets}))
        .map_err(|_| AppError::internal("Could not build the dashboard"))
}
/// The widget titles of the dashboard, for the preview before it is created.
pub fn widget_titles(
    region: &Region,
    instance_id: &str,
    volumes: &[Volume],
) -> Result<Vec<String>, AppError> {
    let body = dashboard_body(region, instance_id, volumes)?;
    let v: Value = serde_json::from_str(&body)
        .map_err(|_| AppError::internal("Could not build the dashboard"))?;
    Ok(v["widgets"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(|x| x["properties"]["title"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default())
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

    const INST: &str = "i-0123456789abcdef0";
    #[test]
    fn body_has_the_legacy_and_extra_widgets_per_volume() {
        let mut second = vol("vol-0123456789abcdef1", None, None);
        second.volume_type = "gp2".to_owned();
        let vols = [vol("vol-0123456789abcdef0", Some(3000), Some(125)), second];
        let body = dashboard_body(&region(), INST, &vols).unwrap();
        let v: Value = serde_json::from_str(&body).unwrap();
        let w = v["widgets"].as_array().unwrap();
        // gp3: IOPS, throughput, queue. gp2: IOPS, throughput, queue, burst balance. One agent widget.
        assert_eq!(w.len(), 3 + 4 + 1);
        assert_eq!(w[0]["properties"]["period"], 60);
        assert_eq!(
            w[0]["properties"]["annotations"]["horizontal"][0]["value"],
            3000
        );
        assert_eq!(
            w[1]["properties"]["annotations"]["horizontal"][0]["value"],
            125
        );
        assert!(w[3]["properties"].get("annotations").is_none());
        assert!(body.contains("m3/PERIOD(m3)/1048576"));
        assert!(body.contains("(m1+m2)/(PERIOD(m1)-m5)"));
        assert!(body.contains("VolumeReadBytes"));
        assert!(body.contains("VolumeQueueLength"));
        assert!(body.contains("VolumeIdleTime"));
        assert!(body.contains("BurstBalance"));
        assert!(!body.contains("VolumeThroughputPercentage"));
        assert!(body.contains("CWAgent"));
        assert!(body.contains("disk_used_percent"));
        assert_eq!(w[3]["y"], 12);
    }
    #[test]
    fn provisioned_iops_volumes_get_the_throughput_percentage() {
        let mut v = vol("vol-0123456789abcdef0", Some(6000), None);
        v.volume_type = "io2".to_owned();
        let body = dashboard_body(&region(), INST, &[v]).unwrap();
        assert!(body.contains("VolumeThroughputPercentage"));
        assert!(!body.contains("BurstBalance"));
    }
    #[test]
    fn bulk_dashboards_are_named_by_instance_or_filter_and_a_part_number() {
        assert_eq!(
            bulk_dashboard_name("i-0123456789abcdef0", 1).unwrap(),
            "SpiceConex-EBS-i-0123456789abcdef0-1"
        );
        assert_eq!(
            bulk_dashboard_name("unattached", 12).unwrap(),
            "SpiceConex-EBS-unattached-12"
        );
        for (label, part) in [
            ("", 1),
            ("everything", 1),
            ("mi-0123456789abcdef0", 1),
            ("i-xyz", 1),
            ("gp2", 0),
            ("gp2", 100),
        ] {
            assert!(bulk_dashboard_name(label, part).is_err(), "{label} {part}");
        }
        // The allow-list of names the app may write knows both forms and nothing near them.
        assert!(is_volume_dashboard_name("SpiceConex-EBS-attached-3"));
        assert!(is_volume_dashboard_name(
            "SpiceConex-EBS-i-0123456789abcdef0-2"
        ));
        assert!(is_volume_dashboard_name(
            "SpiceConex-EBS-vol-0123456789abcdef0-and-1-more"
        ));
        for bad in [
            "SpiceConex-EBS-attached-0",
            "SpiceConex-EBS-attached-100",
            "SpiceConex-EBS-attached-01",
            "SpiceConex-EBS-other-1",
            "SpiceConex-EBS-attached-1,x",
            "SpiceConex-EBS-attached",
            "Other-EBS-attached-1",
        ] {
            assert!(!is_volume_dashboard_name(bad), "{bad}");
        }
    }
    #[test]
    fn volume_dashboards_have_a_stable_checked_name_and_no_agent_widget() {
        let a = "vol-0123456789abcdef0".to_owned();
        let b = "vol-0123456789abcdef1".to_owned();
        assert_eq!(
            volume_dashboard_name(std::slice::from_ref(&a)).unwrap(),
            "SpiceConex-EBS-vol-0123456789abcdef0"
        );
        let two = volume_dashboard_name(&[b.clone(), a.clone()]).unwrap();
        assert_eq!(two, "SpiceConex-EBS-vol-0123456789abcdef0-and-1-more");
        assert_eq!(two, volume_dashboard_name(&[a.clone(), b.clone()]).unwrap());
        assert!(is_volume_dashboard_name(&two));
        assert!(is_volume_dashboard_name(
            "SpiceConex-EBS-vol-0123456789abcdef0"
        ));
        assert!(!is_volume_dashboard_name(
            "SpiceConex-EBS-vol-0123456789abcdef0-and-x-more"
        ));
        assert!(!is_volume_dashboard_name("SpiceConex-EBS-other"));
        assert!(volume_dashboard_name(&[]).is_err());
        assert!(volume_dashboard_name(&["vol-x".to_owned()]).is_err());
        let body = volume_dashboard_body(&region(), &[vol(&a, None, None)]).unwrap();
        assert!(body.contains("(m1+m2)/(PERIOD(m1)-m5)"));
        assert!(!body.contains("CWAgent"));
    }
    #[test]
    fn region_volume_problems() {
        let rv = |state: &str, t: &str, attached: bool, enc: bool| RegionVolume {
            volume: Volume {
                state: state.to_owned(),
                volume_type: t.to_owned(),
                ..vol("vol-0123456789abcdef0", None, None)
            },
            name: None,
            availability_zone: "eu-west-1a".to_owned(),
            encrypted: enc,
            instance_ids: if attached {
                vec!["i-0123456789abcdef0".to_owned()]
            } else {
                vec![]
            },
            created: None,
        };
        assert!(rv("in-use", "gp3", true, true).problems().is_empty());
        assert_eq!(rv("available", "gp3", false, true).problems().len(), 1);
        assert!(rv("in-use", "gp2", true, true).problems()[0].starts_with("gp2"));
        assert_eq!(rv("error", "gp3", true, false).problems().len(), 2);
    }
    #[test]
    fn titles_for_the_preview() {
        let t =
            widget_titles(&region(), INST, &[vol("vol-0123456789abcdef0", None, None)]).unwrap();
        assert_eq!(t.len(), 4);
        assert!(t[0].contains("vol-0123456789abcdef0") && t[0].contains("IOPS"));
        assert!(t[3].contains("CloudWatch agent"));
    }
    #[test]
    fn body_rejects_no_volumes_and_bad_ids() {
        assert!(dashboard_body(&region(), INST, &[]).is_err());
        assert!(dashboard_body(&region(), INST, &[vol("vol-zz", None, None)]).is_err());
        assert!(dashboard_body(
            &region(),
            "mi-0123456789abcdef0",
            &[vol("vol-0123456789abcdef0", None, None)]
        )
        .is_err());
    }
}
