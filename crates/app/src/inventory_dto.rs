//! Display structs of the Inventory screen (ADR-0017). Every text came from AWS and goes through
//! `redact` here, including each key and string of the configuration item JSON.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use spice_core::domain::inventory::{Aggregator, AggregatorSource, ResourceCount};
use spice_core::redact::redact;
use spice_core::services::inventory::{ItemView, ListingView, ProjectedRow};
use ts_rs::TS;

fn small(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InventoryAggregatorDto {
    pub name: String,
    /// `Organization` or `Accounts`.
    pub source: String,
    pub accounts: Vec<String>,
    pub regions: Vec<String>,
    pub all_regions: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InventoryAggregatorListDto {
    pub items: Vec<InventoryAggregatorDto>,
    pub calls: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InventoryCountDto {
    pub key: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InventoryCountListDto {
    pub items: Vec<InventoryCountDto>,
    pub total: u32,
    pub calls: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InventoryRowDto {
    /// Position in the loaded result. The detail is asked for by this index only.
    pub index: u32,
    pub resource_id: String,
    pub resource_name: Option<String>,
    pub resource_type: String,
    pub account_id: String,
    pub region: String,
    pub availability_zone: Option<String>,
    pub created: Option<String>,
    pub arn: Option<String>,
    /// `key=value`, in the order AWS returned them.
    pub tags: Vec<String>,
    /// One value per requested field, in the same order.
    pub values: Vec<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InventoryListingDto {
    /// Identifies the listing (one per Inventory tab).
    pub id: u32,
    pub aggregator: String,
    /// The advanced query that ran, read-only text.
    pub query: String,
    pub rows: Vec<InventoryRowDto>,
    pub fields: Vec<String>,
    pub field_keys: Vec<String>,
    pub more: bool,
    pub capped: bool,
    pub limit: u32,
    pub skipped: u32,
    pub calls: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InventoryItemDto {
    /// The configuration item as JSON text (keys and strings redacted). Rendered as text.
    pub json: String,
    /// True when Config refused the item and the row from the query is shown instead.
    pub from_query: bool,
    pub note: Option<String>,
    pub calls: u32,
}

/// What the screen sends to start a listing. Validated in `api.rs` and again in `QuerySpec::new`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct InventoryRunRequest {
    pub aggregator: String,
    pub resource_type: String,
    /// Global search text. With it `resource_type` may be empty (all types).
    pub search: Option<String>,
    pub account_id: Option<String>,
    pub region: Option<String>,
    pub limit: Option<u32>,
    pub fields: Vec<String>,
}

impl From<&Aggregator> for InventoryAggregatorDto {
    fn from(a: &Aggregator) -> Self {
        Self {
            name: spice_core::redact::redact_name(&a.name),
            source: match a.source {
                AggregatorSource::Organization => "Organization",
                AggregatorSource::Accounts => "Accounts",
            }
            .to_owned(),
            accounts: a
                .accounts
                .iter()
                .map(|s| spice_core::redact::redact_name(s))
                .collect(),
            regions: a
                .regions
                .iter()
                .map(|s| spice_core::redact::redact_name(s))
                .collect(),
            all_regions: a.all_regions,
        }
    }
}

impl InventoryCountListDto {
    pub fn new(items: &[ResourceCount], calls: u64) -> Self {
        Self {
            total: small(items.iter().map(|c| c.count).sum()),
            items: items
                .iter()
                .map(|c| InventoryCountDto {
                    key: spice_core::redact::redact_name(&c.key),
                    count: small(c.count),
                })
                .collect(),
            calls: small(calls),
        }
    }
}

impl From<&ProjectedRow> for InventoryRowDto {
    fn from(r: &ProjectedRow) -> Self {
        Self {
            index: u32::try_from(r.index).unwrap_or(u32::MAX),
            resource_id: spice_core::redact::redact_name(&r.key.resource_id),
            resource_name: Some(spice_core::redact::redact_name(
                &spice_core::domain::inventory::display_name(
                    r.key.resource_name.as_deref(),
                    &r.tags,
                    &r.key.resource_id,
                ),
            )),
            resource_type: spice_core::redact::redact_name(&r.key.resource_type),
            account_id: spice_core::redact::redact_name(&r.key.account_id),
            region: spice_core::redact::redact_name(&r.key.region),
            availability_zone: r
                .availability_zone
                .as_deref()
                .map(spice_core::redact::redact_name),
            created: ro(&r.created),
            arn: r.arn.as_deref().map(spice_core::redact::redact_name),
            tags: r
                .tags
                .iter()
                .map(|(k, v)| spice_core::redact::redact_name(&format!("{k}={v}")))
                .collect(),
            values: r.values.iter().map(ro).collect(),
        }
    }
}

impl From<&ListingView> for InventoryListingDto {
    fn from(v: &ListingView) -> Self {
        Self {
            id: v.id,
            aggregator: spice_core::redact::redact_name(&v.aggregator),
            query: spice_core::redact::redact_name(&v.query),
            rows: v.rows.iter().map(InventoryRowDto::from).collect(),
            fields: v.fields.clone(),
            field_keys: v
                .field_keys
                .iter()
                .map(|s| spice_core::redact::redact_name(s))
                .collect(),
            more: v.more,
            capped: v.capped,
            limit: v.limit,
            skipped: u32::try_from(v.skipped).unwrap_or(u32::MAX),
            calls: small(v.calls),
        }
    }
}

/// Redact every key and string of a JSON value.
pub fn redact_json(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(redact(s)),
        Value::Array(a) => Value::Array(a.iter().map(redact_json).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, v)| (redact(k), redact_json(v))).collect())
        }
        other => other.clone(),
    }
}

impl From<&ItemView> for InventoryItemDto {
    fn from(i: &ItemView) -> Self {
        Self {
            json: serde_json::to_string_pretty(&redact_json(&i.item)).unwrap_or_default(),
            from_query: i.from_query,
            note: ro(&i.note),
            calls: small(i.calls),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn json_strings_and_keys_are_redacted() {
        // Built at run time so the source holds no key-shaped literal.
        let k1 = format!("AKIA{}", "ABCDEFGHIJKLMNOP");
        let k2 = format!("AKIA{}", "ABCDEFGHIJKLMNOQ");
        let mut m = serde_json::Map::new();
        m.insert("a".to_owned(), Value::String(k1.clone()));
        m.insert("n".to_owned(), Value::from(3));
        m.insert(k2.clone(), Value::Bool(true));
        let text = serde_json::to_string(&redact_json(&Value::Object(m))).unwrap();
        assert!(!text.contains(&k1));
        assert!(!text.contains(&k2));
        assert!(text.contains("\"n\":3"));
    }
}
