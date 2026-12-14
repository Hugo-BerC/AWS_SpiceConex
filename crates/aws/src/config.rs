//! AWS Config aggregator calls (Inventory, ADR-0017): aggregators, discovered-resource counts,
//! advanced query and one configuration item. All with the read client (standard retry, so
//! throttling is retried). Read-only. Configuration content is never logged.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_config as cfg;
use aws_smithy_types::date_time::Format;
use aws_smithy_types::error::metadata::ProvideErrorMetadata;
use aws_smithy_types::DateTime;
use core::domain::inventory::{
    Aggregator, AggregatorSource, CountFilter, CountGroup, ResourceCount, ResourceKey,
};
use core::error::{AppError, ErrorKind};
use core::ports::{ConfigQueryPage, Scope};
use serde_json::{json, Map, Value};
use std::error::Error;
use std::fmt::Debug;

/// IAM actions of the Inventory module, for documentation only.
pub const INVENTORY_ACTIONS: &[&str] = &[
    "config:DescribeConfigurationAggregators",
    "config:GetAggregateDiscoveredResourceCounts",
    "config:SelectAggregateResourceConfig",
    "config:GetAggregateResourceConfig",
];

const MAX_AGGREGATORS: usize = 500;
const MAX_GROUPS: usize = 5000;
/// `GetAggregateDiscoveredResourceCounts` accepts at most 1000 per page.
const COUNT_PAGE: i32 = 1000;

/// Config error codes that need their own text. Everything else goes through `map_sdk_error`.
fn map_config_error<E, R>(
    action: &str,
    err: &aws_smithy_runtime_api::client::result::SdkError<E, R>,
) -> AppError
where
    E: Error + ProvideErrorMetadata + Send + Sync + 'static,
    R: Debug,
{
    let msg = |kind, text: &str| {
        let detail = aws_smithy_types::error::display::DisplayErrorContext(err).to_string();
        AppError::new(kind, text, &detail, true)
    };
    match ProvideErrorMetadata::code(err) {
        Some("NoSuchConfigurationAggregatorException") => msg(
            ErrorKind::NotFound,
            "The aggregator was not found in this account and region. Check that the profile is the Config delegated administrator (or aggregator) account and the region is the aggregator's region.",
        ),
        Some("ResourceNotDiscoveredException") => msg(
            ErrorKind::NotFound,
            "AWS Config has not discovered this resource. It may be deleted or not recorded.",
        ),
        Some("OversizedConfigurationItemException") => msg(
            ErrorKind::Validation,
            "The configuration item is too large for the AWS Config API.",
        ),
        Some("InvalidExpressionException") => msg(
            ErrorKind::Validation,
            "AWS Config rejected the query for this resource type.",
        ),
        Some("InvalidNextTokenException") => msg(
            ErrorKind::Validation,
            "The page token expired. Run the query again.",
        ),
        Some("NoAvailableConfigurationRecorderException") => msg(
            ErrorKind::NotFound,
            "AWS Config has no configuration recorder in this account and region.",
        ),
        _ => map_sdk_error(action, err),
    }
}

fn aggregator_from(a: &cfg::types::ConfigurationAggregator) -> Option<Aggregator> {
    let name = a.configuration_aggregator_name()?.to_owned();
    if let Some(org) = a.organization_aggregation_source() {
        return Some(Aggregator {
            name,
            source: AggregatorSource::Organization,
            accounts: Vec::new(),
            regions: org.aws_regions().to_vec(),
            all_regions: org.all_aws_regions(),
        });
    }
    let mut out = Aggregator {
        name,
        source: AggregatorSource::Accounts,
        ..Aggregator::default()
    };
    for s in a.account_aggregation_sources() {
        out.accounts.extend(s.account_ids().iter().cloned());
        out.regions.extend(s.aws_regions().iter().cloned());
        out.all_regions |= s.all_aws_regions();
    }
    out.accounts.sort();
    out.accounts.dedup();
    out.regions.sort();
    out.regions.dedup();
    Some(out)
}

fn time(t: Option<&DateTime>) -> Value {
    t.and_then(|t| t.fmt(Format::DateTime).ok())
        .map_or(Value::Null, Value::String)
}

fn opt(s: Option<&str>) -> Value {
    s.map_or(Value::Null, |s| Value::String(s.to_owned()))
}

/// A JSON text value as JSON, or as a string when it does not parse.
fn embedded(s: Option<&str>) -> Value {
    match s {
        None => Value::Null,
        Some(s) => serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.to_owned())),
    }
}

/// The configuration item in the shape of the Config JSON, with `configuration` and each
/// supplementary value parsed.
pub(crate) fn item_json(c: &cfg::types::ConfigurationItem) -> Value {
    let mut tags = Map::new();
    if let Some(t) = c.tags() {
        let mut keys: Vec<_> = t.keys().collect();
        keys.sort();
        for k in keys {
            tags.insert(k.clone(), Value::String(t[k].clone()));
        }
    }
    let mut supp = Map::new();
    if let Some(s) = c.supplementary_configuration() {
        let mut keys: Vec<_> = s.keys().collect();
        keys.sort();
        for k in keys {
            supp.insert(k.clone(), embedded(Some(&s[k])));
        }
    }
    let relationships: Vec<Value> = c
        .relationships()
        .iter()
        .map(|r| {
            json!({
                "resourceType": r.resource_type().map(|t| t.as_str().to_owned()),
                "resourceId": r.resource_id(),
                "resourceName": r.resource_name(),
                "relationshipName": r.relationship_name(),
            })
        })
        .collect();
    json!({
        "version": opt(c.version()),
        "accountId": opt(c.account_id()),
        "configurationItemCaptureTime": time(c.configuration_item_capture_time()),
        "configurationItemStatus": c.configuration_item_status().map(|s| s.as_str().to_owned()),
        "configurationStateId": opt(c.configuration_state_id()),
        "arn": opt(c.arn()),
        "resourceType": c.resource_type().map(|t| t.as_str().to_owned()),
        "resourceId": opt(c.resource_id()),
        "resourceName": opt(c.resource_name()),
        "awsRegion": opt(c.aws_region()),
        "availabilityZone": opt(c.availability_zone()),
        "resourceCreationTime": time(c.resource_creation_time()),
        "tags": tags,
        "relationships": relationships,
        "configuration": embedded(c.configuration()),
        "supplementaryConfiguration": supp,
    })
}

impl SdkAws {
    pub(crate) async fn do_describe_config_aggregators(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<Aggregator>, AppError> {
        let client = cfg::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_configuration_aggregators()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_config_error("config:DescribeConfigurationAggregators", &e))?;
            out.extend(
                page.configuration_aggregators()
                    .iter()
                    .filter_map(aggregator_from),
            );
            token = page
                .next_token()
                .filter(|t| !t.is_empty())
                .map(str::to_owned);
            if token.is_none() || out.len() >= MAX_AGGREGATORS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_aggregate_resource_counts(
        &self,
        scope: &Scope<'_>,
        aggregator: &str,
        group: CountGroup,
        filter: &CountFilter,
    ) -> Result<Vec<ResourceCount>, AppError> {
        use cfg::types::ResourceCountGroupKey as G;
        let client = cfg::Client::new(&self.sdk_config(scope));
        let key = match group {
            CountGroup::ResourceType => G::ResourceType,
            CountGroup::AccountId => G::AccountId,
            CountGroup::AwsRegion => G::AwsRegion,
        };
        let filters = cfg::types::ResourceCountFilters::builder()
            .set_resource_type(
                filter
                    .resource_type
                    .as_deref()
                    .map(cfg::types::ResourceType::from),
            )
            .set_account_id(filter.account_id.clone())
            .set_region(filter.region.clone())
            .build();
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .get_aggregate_discovered_resource_counts()
                .configuration_aggregator_name(aggregator)
                .group_by_key(key.clone())
                .filters(filters.clone())
                .limit(COUNT_PAGE)
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_config_error("config:GetAggregateDiscoveredResourceCounts", &e))?;
            out.extend(
                page.grouped_resource_counts()
                    .iter()
                    .map(|g| ResourceCount {
                        key: g.group_name().to_owned(),
                        count: u64::try_from(g.resource_count()).unwrap_or(0),
                    }),
            );
            token = page
                .next_token()
                .filter(|t| !t.is_empty())
                .map(str::to_owned);
            if token.is_none() || out.len() >= MAX_GROUPS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_select_aggregate_resource_config(
        &self,
        scope: &Scope<'_>,
        aggregator: &str,
        query: &str,
        limit: u32,
        next_token: Option<&str>,
    ) -> Result<ConfigQueryPage, AppError> {
        let client = cfg::Client::new(&self.sdk_config(scope));
        let page = client
            .select_aggregate_resource_config()
            .configuration_aggregator_name(aggregator)
            .expression(query)
            .limit(i32::try_from(limit.min(100)).unwrap_or(100))
            .set_next_token(next_token.map(str::to_owned))
            .send()
            .await
            .map_err(|e| map_config_error("config:SelectAggregateResourceConfig", &e))?;
        Ok(ConfigQueryPage {
            results: page.results().to_vec(),
            next_token: page
                .next_token()
                .filter(|t| !t.is_empty())
                .map(str::to_owned),
        })
    }

    pub(crate) async fn do_get_aggregate_resource_config(
        &self,
        scope: &Scope<'_>,
        aggregator: &str,
        key: &ResourceKey,
    ) -> Result<Value, AppError> {
        let client = cfg::Client::new(&self.sdk_config(scope));
        let id = cfg::types::AggregateResourceIdentifier::builder()
            .source_account_id(&key.account_id)
            .source_region(&key.region)
            .resource_id(&key.resource_id)
            .resource_type(cfg::types::ResourceType::from(key.resource_type.as_str()))
            .set_resource_name(key.resource_name.clone())
            .build()
            .map_err(|_| AppError::validation("Incomplete resource identifier"))?;
        let out = client
            .get_aggregate_resource_config()
            .configuration_aggregator_name(aggregator)
            .resource_identifier(id)
            .send()
            .await
            .map_err(|e| map_config_error("config:GetAggregateResourceConfig", &e))?;
        out.configuration_item()
            .map(item_json)
            .ok_or_else(|| AppError::not_found("AWS Config returned no configuration item"))
    }
}
