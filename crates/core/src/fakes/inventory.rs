//! AWS Config aggregator state of `FakeAws` (Inventory, ADR-0017): aggregators, synthetic
//! resources, the counts call, a small reader of the backend-built query (type, account and
//! region values only), paging by index, and error injection keyed by IAM action name. Demo
//! data: two aggregators, six resource types, 330 EC2 instances across three accounts.
use crate::domain::inventory::{
    Aggregator, AggregatorSource, CountFilter, CountGroup, ResourceCount, ResourceKey,
};
use crate::error::AppError;
use crate::ports::ConfigQueryPage;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct FakeResource {
    pub aggregator: String,
    pub account: String,
    pub region: String,
    pub rtype: String,
    pub id: String,
    pub name: Option<String>,
    pub az: Option<String>,
    pub tags: Vec<(String, String)>,
    pub config: Value,
}

#[derive(Default)]
pub(super) struct InventoryState {
    pub aggregators: Vec<Aggregator>,
    pub resources: Vec<FakeResource>,
    pub errors: Vec<(String, AppError)>,
    /// Queries received, in order.
    pub queries: Vec<String>,
}

/// Value after `<field> = '` in a query, up to the next quote.
fn quoted<'a>(query: &'a str, field: &str) -> Option<&'a str> {
    let at = query.find(&format!("{field} = '"))? + field.len() + 4;
    let rest = &query[at..];
    Some(&rest[..rest.find('\'')?])
}

fn not_found(text: &str) -> AppError {
    AppError::not_found(text)
}

impl InventoryState {
    pub fn fail(&self, action: &str) -> Option<AppError> {
        self.errors
            .iter()
            .find(|(a, _)| a == action)
            .map(|(_, e)| e.clone())
    }

    fn known(&self, aggregator: &str) -> Result<(), AppError> {
        if self.aggregators.iter().any(|a| a.name == aggregator) {
            Ok(())
        } else {
            Err(not_found(
                "The aggregator was not found in this account and region",
            ))
        }
    }

    pub fn counts(
        &self,
        aggregator: &str,
        group: CountGroup,
        f: &CountFilter,
    ) -> Result<Vec<ResourceCount>, AppError> {
        if let Some(e) = self.fail("config:GetAggregateDiscoveredResourceCounts") {
            return Err(e);
        }
        self.known(aggregator)?;
        let mut m: BTreeMap<String, u64> = BTreeMap::new();
        for r in self.resources.iter().filter(|r| {
            r.aggregator == aggregator
                && f.resource_type.as_ref().is_none_or(|t| *t == r.rtype)
                && f.account_id.as_ref().is_none_or(|a| *a == r.account)
                && f.region.as_ref().is_none_or(|g| *g == r.region)
        }) {
            let key = match group {
                CountGroup::ResourceType => &r.rtype,
                CountGroup::AccountId => &r.account,
                CountGroup::AwsRegion => &r.region,
            };
            *m.entry(key.clone()).or_default() += 1;
        }
        Ok(m.into_iter()
            .map(|(key, count)| ResourceCount { key, count })
            .collect())
    }

    pub fn select(
        &mut self,
        aggregator: &str,
        query: &str,
        limit: u32,
        token: Option<&str>,
    ) -> Result<ConfigQueryPage, AppError> {
        if let Some(e) = self.fail("config:SelectAggregateResourceConfig") {
            return Err(e);
        }
        self.known(aggregator)?;
        self.queries.push(query.to_owned());
        let rtype = quoted(query, "resourceType");
        let account = quoted(query, "accountId");
        let region = quoted(query, "awsRegion");
        let start: usize = match token {
            None => 0,
            Some(t) => t
                .parse()
                .map_err(|_| AppError::validation("Invalid next token"))?,
        };
        let matching: Vec<&FakeResource> = self
            .resources
            .iter()
            .filter(|r| {
                r.aggregator == aggregator
                    && rtype.is_none_or(|t| t == r.rtype)
                    && account.is_none_or(|a| a == r.account)
                    && region.is_none_or(|g| g == r.region)
            })
            .collect();
        let end = (start + limit as usize).min(matching.len());
        let results = matching
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .map(|r| query_result(r).to_string())
            .collect();
        Ok(ConfigQueryPage {
            results,
            next_token: (end < matching.len()).then(|| end.to_string()),
        })
    }

    pub fn item(&self, aggregator: &str, key: &ResourceKey) -> Result<Value, AppError> {
        if let Some(e) = self.fail("config:GetAggregateResourceConfig") {
            return Err(e);
        }
        self.known(aggregator)?;
        let r = self
            .resources
            .iter()
            .find(|r| {
                r.aggregator == aggregator
                    && r.account == key.account_id
                    && r.region == key.region
                    && r.id == key.resource_id
                    && r.rtype == key.resource_type
            })
            .ok_or_else(|| {
                not_found("AWS Config has not discovered this resource (it may be deleted)")
            })?;
        Ok(full_item(r))
    }
}

fn arn(r: &FakeResource) -> String {
    let service = r.rtype.split("::").nth(1).unwrap_or("x").to_lowercase();
    format!("arn:aws:{service}:{}:{}:{}", r.region, r.account, r.id)
}

fn query_result(r: &FakeResource) -> Value {
    json!({
        "resourceId": r.id,
        "resourceName": r.name,
        "resourceType": r.rtype,
        "accountId": r.account,
        "awsRegion": r.region,
        "availabilityZone": r.az,
        "resourceCreationTime": "2026-06-01T09:30:00.000Z",
        "arn": arn(r),
        "tags": r.tags.iter().map(|(k, v)| json!({"key": k, "value": v})).collect::<Vec<_>>(),
        "configuration": r.config,
    })
}

fn full_item(r: &FakeResource) -> Value {
    let tags: serde_json::Map<String, Value> = r
        .tags
        .iter()
        .map(|(k, v)| (k.clone(), Value::String(v.clone())))
        .collect();
    let relationships: Vec<Value> = if r.rtype == "AWS::EC2::Instance" {
        vec![
            json!({"resourceType": "AWS::EC2::SecurityGroup", "resourceId": "sg-0demo00000000001", "relationshipName": "Is associated with SecurityGroup"}),
            json!({"resourceType": "AWS::EC2::Subnet", "resourceId": "subnet-0demo0000000001", "relationshipName": "Is contained in Subnet"}),
        ]
    } else {
        Vec::new()
    };
    json!({
        "version": "1.3",
        "accountId": r.account,
        "configurationItemCaptureTime": "2026-12-14T08:00:00.000Z",
        "configurationItemStatus": "OK",
        "configurationStateId": "1765699200000",
        "arn": arn(r),
        "resourceType": r.rtype,
        "resourceId": r.id,
        "resourceName": r.name,
        "awsRegion": r.region,
        "availabilityZone": r.az,
        "resourceCreationTime": "2026-06-01T09:30:00.000Z",
        "tags": tags,
        "relationships": relationships,
        "configuration": r.config,
        "supplementaryConfiguration": {},
    })
}

pub const DEMO_ACCOUNTS: [&str; 3] = ["111111111111", "222222222222", "333333333333"];
const REGIONS: [&str; 2] = ["eu-west-1", "us-east-1"];
const TYPES: [&str; 3] = ["t3.micro", "m5.large", "c6i.xlarge"];
const VOLUME_TYPES: [&str; 3] = ["gp3", "gp2", "io2"];
const ENGINES: [&str; 2] = ["postgres", "mysql"];
const RUNTIMES: [&str; 2] = ["python3.12", "nodejs20.x"];
const STATES: [(&str, u32); 3] = [("running", 16), ("stopped", 80), ("running", 16)];

fn env(i: usize) -> &'static str {
    ["dev", "stage", "prod"][i % 3]
}

#[allow(clippy::too_many_arguments)]
fn res(
    aggregator: &str,
    account: &str,
    i: usize,
    rtype: &str,
    id: String,
    name: Option<String>,
    with_az: bool,
    config: Value,
) -> FakeResource {
    let region = REGIONS[i % 2];
    FakeResource {
        aggregator: aggregator.to_owned(),
        account: account.to_owned(),
        region: region.to_owned(),
        rtype: rtype.to_owned(),
        az: with_az.then(|| format!("{region}{}", ["a", "b", "c"][i % 3])),
        tags: {
            let mut t = vec![("Env".to_owned(), env(i).to_owned())];
            if let Some(n) = &name {
                t.insert(0, ("Name".to_owned(), n.clone()));
            }
            t
        },
        id,
        name,
        config,
    }
}

fn demo_resources(aggregator: &str, accounts: &[&str]) -> Vec<FakeResource> {
    let mut out = Vec::new();
    for (a, account) in accounts.iter().enumerate() {
        for i in 0..110 {
            let n = a * 1000 + i;
            let id = format!("i-0demo{n:012x}");
            let (state, code) = STATES[i % 3];
            out.push(res(
                aggregator,
                account,
                i,
                "AWS::EC2::Instance",
                id.clone(),
                Some(format!("demo-{}-{i:03}", env(i))),
                true,
                json!({
                    "instanceId": id,
                    "instanceType": TYPES[i % 3],
                    "imageId": "ami-0demo000000000001",
                    "state": {"name": state, "code": code},
                    "privateIpAddress": format!("198.51.100.{}", i + 1),
                    "vpcId": "vpc-0demo0000000001",
                    "subnetId": "subnet-0demo0000000001",
                    "platformDetails": if i % 5 == 0 { "Windows" } else { "Linux/UNIX" },
                    "launchTime": "2026-06-01T09:30:00.000Z",
                    "monitoring": {"state": "disabled"},
                    "securityGroups": [{"groupId": "sg-0demo00000000001", "groupName": "web"}],
                }),
            ));
        }
        for i in 0..50 {
            let id = format!("vol-0demo{:012x}", a * 1000 + i);
            out.push(res(
                aggregator,
                account,
                i,
                "AWS::EC2::Volume",
                id.clone(),
                None,
                true,
                json!({"volumeId": id, "size": 20 + i % 5 * 20, "volumeType": VOLUME_TYPES[i % 3],
                       "encrypted": i % 4 != 0, "state": "in-use", "iops": 3000}),
            ));
        }
        for i in 0..15 {
            let name = format!("demo-{account}-bucket-{i:02}");
            out.push(res(
                aggregator,
                account,
                i,
                "AWS::S3::Bucket",
                name.clone(),
                Some(name.clone()),
                false,
                json!({"name": name, "creationDate": "2026-03-01T09:30:00.000Z",
                       "owner": {"displayName": null, "id": "demo-owner"}}),
            ));
        }
        for i in 0..20 {
            let id = format!("sg-0demo{:012x}", a * 1000 + i);
            out.push(res(
                aggregator,
                account,
                i,
                "AWS::EC2::SecurityGroup",
                id.clone(),
                Some(format!("demo-sg-{i:02}")),
                false,
                json!({"groupId": id, "groupName": format!("demo-sg-{i:02}"), "vpcId": "vpc-0demo0000000001",
                       "description": "Demo security group",
                       "ipPermissions": [{"ipProtocol": "tcp", "fromPort": 443, "toPort": 443,
                                          "ipv4Ranges": [{"cidrIp": "192.0.2.0/24"}]}]}),
            ));
        }
        for i in 0..4 {
            let name = format!("demo-db-{a}{i}");
            out.push(res(
                aggregator,
                account,
                i,
                "AWS::RDS::DBInstance",
                format!("db-DEMO{a}{i:018}"),
                Some(name.clone()),
                true,
                json!({"dBInstanceIdentifier": name, "engine": ENGINES[i % 2],
                       "dBInstanceClass": "db.t4g.medium", "multiAZ": i % 2 == 0,
                       "dBInstanceStatus": "available", "allocatedStorage": 100}),
            ));
        }
        for i in 0..10 {
            let name = format!("demo-fn-{i:02}");
            out.push(res(
                aggregator,
                account,
                i,
                "AWS::Lambda::Function",
                name.clone(),
                Some(name.clone()),
                false,
                json!({"functionName": name, "runtime": RUNTIMES[i % 2],
                       "memorySize": 128 * (1 + i % 4), "timeout": 30, "handler": "app.handler"}),
            ));
        }
    }
    out
}

pub(super) fn demo_inventory() -> InventoryState {
    let mut resources = demo_resources("org-aggregator", &DEMO_ACCOUNTS);
    resources.extend(demo_resources("workloads-aggregator", &DEMO_ACCOUNTS[..2]));
    InventoryState {
        aggregators: vec![
            Aggregator {
                name: "org-aggregator".to_owned(),
                source: AggregatorSource::Organization,
                accounts: Vec::new(),
                regions: Vec::new(),
                all_regions: true,
            },
            Aggregator {
                name: "workloads-aggregator".to_owned(),
                source: AggregatorSource::Accounts,
                accounts: DEMO_ACCOUNTS[..2].iter().map(|s| (*s).to_owned()).collect(),
                regions: REGIONS.iter().map(|s| (*s).to_owned()).collect(),
                all_regions: false,
            },
        ],
        resources,
        errors: Vec::new(),
        queries: Vec::new(),
    }
}
