//! Inventory through an AWS Config aggregator (ADR-0017): aggregators, discovered-resource counts,
//! the advanced query the backend builds, and the mapping of query results. Plain data and pure
//! functions. Every text that came from AWS is untrusted.
use crate::error::AppError;
use serde_json::Value;

/// Rows one query page asks for. `SelectAggregateResourceConfig` accepts at most 100.
pub const PAGE_SIZE: u32 = 100;
/// Default and bounds of the loaded-row cap.
pub const DEFAULT_ROW_LIMIT: u32 = 5000;
pub const MIN_ROW_LIMIT: u32 = 100;
pub const MAX_ROW_LIMIT: u32 = 20_000;
/// Extra columns the user may pick at once.
pub const MAX_FIELDS: usize = 30;
/// Offered field paths are capped so a hostile configuration cannot grow the list without end.
pub const MAX_FIELD_KEYS: usize = 300;
/// Projected values longer than this are cut (the detail panel shows the full item).
pub const MAX_CELL_CHARS: usize = 300;

/// The metadata the query selects, in order. `tags` and `configuration` follow.
pub const SELECTED: &[&str] = &[
    "resourceId",
    "resourceName",
    "resourceType",
    "accountId",
    "awsRegion",
    "availabilityZone",
    "resourceCreationTime",
    "arn",
    "tags",
    "configuration",
];

/// A configuration aggregator from `DescribeConfigurationAggregators`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Aggregator {
    pub name: String,
    /// `Organization` or `Accounts`.
    pub source: AggregatorSource,
    /// Account IDs of an account-based aggregator. Empty for an organization.
    pub accounts: Vec<String>,
    /// Regions it aggregates. Empty with `all_regions`.
    pub regions: Vec<String>,
    pub all_regions: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AggregatorSource {
    Organization,
    #[default]
    Accounts,
}

/// What `GetAggregateDiscoveredResourceCounts` groups by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountGroup {
    ResourceType,
    AccountId,
    AwsRegion,
}

impl CountGroup {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "resource_type" => Some(Self::ResourceType),
            "account_id" => Some(Self::AccountId),
            "aws_region" => Some(Self::AwsRegion),
            _ => None,
        }
    }
}

/// One group of the counts call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceCount {
    pub key: String,
    pub count: u64,
}

/// Filters of the counts call. Every value is validated before it is built.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CountFilter {
    pub resource_type: Option<String>,
    pub account_id: Option<String>,
    pub region: Option<String>,
}

/// What a listing asks for. Built only through `QuerySpec::new`, so every part is validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuerySpec {
    /// Empty only for a global search over every resource type.
    resource_type: String,
    account_id: Option<String>,
    region: Option<String>,
    search: Option<String>,
}

impl QuerySpec {
    pub fn new(
        resource_type: &str,
        account_id: Option<&str>,
        region: Option<&str>,
    ) -> Result<Self, AppError> {
        validate_resource_type(resource_type)?;
        if let Some(a) = account_id {
            validate_account_id(a)?;
        }
        if let Some(r) = region {
            crate::domain::region::Region::parse(r)?;
        }
        Ok(Self {
            resource_type: resource_type.to_owned(),
            account_id: account_id.map(str::to_owned),
            region: region.map(str::to_owned),
            search: None,
        })
    }
    /// A global search over name, resource ID, ARN, tags and IP addresses. `resource_type` is
    /// optional. The text is validated by `validate_search`, so it cannot close the literal.
    pub fn search(
        text: &str,
        resource_type: Option<&str>,
        account_id: Option<&str>,
        region: Option<&str>,
    ) -> Result<Self, AppError> {
        validate_search(text)?;
        let mut spec = match resource_type {
            Some(t) if !t.is_empty() => Self::new(t, account_id, region)?,
            _ => {
                let mut s = Self::new("AWS::EC2::Instance", account_id, region)?;
                s.resource_type = String::new();
                s
            }
        };
        spec.search = Some(text.trim().to_owned());
        Ok(spec)
    }

    pub fn resource_type(&self) -> &str {
        &self.resource_type
    }

    /// The advanced query. Values are validated to letters, digits, `:` and `-` only, so no quote
    /// or keyword can reach the text.
    pub fn sql(&self) -> String {
        let mut q = format!("SELECT {} WHERE ", SELECTED.join(", "));
        let mut conds: Vec<String> = Vec::new();
        if !self.resource_type.is_empty() {
            conds.push(format!("resourceType = '{}'", self.resource_type));
        }
        if let Some(s) = &self.search {
            conds.push(format!(
                "(resourceName LIKE '%{s}%' OR resourceId LIKE '%{s}%' OR arn LIKE '%{s}%' \
                 OR tags.tag LIKE '%{s}%' OR configuration.privateIpAddress LIKE '%{s}%' \
                 OR configuration.publicIpAddress LIKE '%{s}%')"
            ));
        }
        if conds.is_empty() {
            conds.push("resourceType LIKE 'AWS::%'".to_owned());
        }
        q.push_str(&conds.join(" AND "));
        if let Some(a) = &self.account_id {
            q.push_str(&format!(" AND accountId = '{a}'"));
        }
        if let Some(r) = &self.region {
            q.push_str(&format!(" AND awsRegion = '{r}'"));
        }
        q
    }
}

/// Search text: 2 to 64 characters of letters, digits, space and `. : / - _ @ =`. No quote,
/// `%`, backslash, semicolon, parenthesis or control character can reach the query. `_` stays
/// (it is a one-character LIKE wildcard, so at worst it matches a little more).
pub fn validate_search(s: &str) -> Result<(), AppError> {
    let t = s.trim();
    let ok = (2..=64).contains(&t.chars().count())
        && t.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | ':' | '/' | '-' | '_' | '@' | '=')
        });
    if ok {
        Ok(())
    } else {
        Err(AppError::validation(
            "Search text: 2 to 64 letters, digits, spaces and . : / - _ @ =",
        ))
    }
}
/// Name shown for a resource: the resource name, else the tag `Name`, else the resource ID.
pub fn display_name(name: Option<&str>, tags: &[(String, String)], resource_id: &str) -> String {
    let non_empty = |s: &str| !s.trim().is_empty();
    if let Some(n) = name.filter(|n| non_empty(n)) {
        return n.to_owned();
    }
    if let Some((_, v)) = tags.iter().find(|(k, v)| k == "Name" && non_empty(v)) {
        return v.clone();
    }
    resource_id.to_owned()
}
/// `AWS::Service::Type`, three parts of ASCII letters and digits, at most 256 characters.
pub fn validate_resource_type(s: &str) -> Result<(), AppError> {
    let parts: Vec<&str> = s.split("::").collect();
    let word = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric());
    if s.len() <= 256 && parts.len() == 3 && parts[0] == "AWS" && word(parts[1]) && word(parts[2]) {
        Ok(())
    } else {
        Err(AppError::validation("Invalid resource type"))
    }
}

/// Twelve ASCII digits.
pub fn validate_account_id(s: &str) -> Result<(), AppError> {
    if s.len() == 12 && s.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(AppError::validation("Invalid account ID"))
    }
}

/// Aggregator names: 1 to 256 letters, digits, `-` and `_` (the API pattern `[\w\-]+`).
pub fn validate_aggregator_name(s: &str) -> Result<(), AppError> {
    if (1..=256).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Ok(())
    } else {
        Err(AppError::validation("Invalid aggregator name"))
    }
}

/// A column path: `configuration.<key>` or `configuration.<key>.<key>`, keys of ASCII letters,
/// digits and `_`, at most 128 characters.
pub fn validate_field(s: &str) -> Result<(), AppError> {
    let mut parts = s.split('.');
    let ok = s.len() <= 128 && parts.next() == Some("configuration") && {
        let rest: Vec<&str> = parts.collect();
        (1..=2).contains(&rest.len())
            && rest
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    };
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid field"))
    }
}

/// Where a resource lives, as `GetAggregateResourceConfig` wants it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResourceKey {
    pub account_id: String,
    pub region: String,
    pub resource_id: String,
    pub resource_type: String,
    pub resource_name: Option<String>,
}

/// One result of the advanced query. `configuration` keeps the parsed JSON so columns can be
/// projected again without another AWS call.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InventoryRow {
    pub key: ResourceKey,
    pub availability_zone: Option<String>,
    pub created: Option<String>,
    pub arn: Option<String>,
    pub tags: Vec<(String, String)>,
    pub configuration: Value,
}

fn text(v: &Value, k: &str) -> Option<String> {
    match v.get(k)? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

impl InventoryRow {
    /// Parse one result string of `SelectAggregateResourceConfig`. `None` when it is not a JSON
    /// object or has no resource ID.
    pub fn from_json(s: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(s).ok()?;
        if !v.is_object() {
            return None;
        }
        let tags = match v.get("tags") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|t| {
                    let k = t.get("key").or_else(|| t.get("tagKey"))?.as_str()?;
                    let val = t
                        .get("value")
                        .or_else(|| t.get("tagValue"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    Some((k.to_owned(), val.to_owned()))
                })
                .collect(),
            Some(Value::Object(m)) => m
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_owned()))
                .collect(),
            _ => Vec::new(),
        };
        // Config sometimes returns `configuration` as a JSON string.
        let configuration = match v.get("configuration") {
            Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::String(s.clone())),
            Some(c) => c.clone(),
            None => Value::Null,
        };
        Some(Self {
            key: ResourceKey {
                account_id: text(&v, "accountId").unwrap_or_default(),
                region: text(&v, "awsRegion").unwrap_or_default(),
                resource_id: text(&v, "resourceId")?,
                resource_type: text(&v, "resourceType").unwrap_or_default(),
                resource_name: text(&v, "resourceName"),
            },
            availability_zone: text(&v, "availabilityZone"),
            created: text(&v, "resourceCreationTime"),
            arn: text(&v, "arn"),
            tags,
            configuration,
        })
    }

    /// The value at a validated `configuration.a` or `configuration.a.b` path, as display text.
    /// Objects and arrays are compact JSON, cut at `MAX_CELL_CHARS`.
    pub fn project(&self, field: &str) -> Option<String> {
        let mut v = &self.configuration;
        for part in field.split('.').skip(1) {
            v = v.get(part)?;
        }
        let s = match v {
            Value::Null => return None,
            Value::String(s) => s.clone(),
            Value::Bool(_) | Value::Number(_) => v.to_string(),
            Value::Array(_) | Value::Object(_) => v.to_string(),
        };
        Some(cut(&s))
    }

    /// The row as a configuration-item-shaped JSON object, for the detail panel when
    /// `GetAggregateResourceConfig` cannot be used.
    pub fn as_item(&self) -> Value {
        let tags: serde_json::Map<String, Value> = self
            .tags
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        serde_json::json!({
            "resourceId": self.key.resource_id,
            "resourceName": self.key.resource_name,
            "resourceType": self.key.resource_type,
            "accountId": self.key.account_id,
            "awsRegion": self.key.region,
            "availabilityZone": self.availability_zone,
            "resourceCreationTime": self.created,
            "arn": self.arn,
            "tags": tags,
            "configuration": self.configuration,
        })
    }
}

fn cut(s: &str) -> String {
    if s.chars().count() > MAX_CELL_CHARS {
        let mut t: String = s.chars().take(MAX_CELL_CHARS).collect();
        t.push('\u{2026}');
        t
    } else {
        s.to_owned()
    }
}

/// Column paths offered from loaded rows: each top-level key of `configuration`, and for object
/// values each key one level down. Sorted, unique, only paths `validate_field` accepts, capped.
pub fn field_keys<'a>(rows: impl IntoIterator<Item = &'a InventoryRow>) -> Vec<String> {
    let mut out = std::collections::BTreeSet::new();
    for r in rows {
        let Value::Object(m) = &r.configuration else {
            continue;
        };
        for (k, v) in m {
            let top = format!("configuration.{k}");
            if validate_field(&top).is_ok() {
                out.insert(top.clone());
                if let Value::Object(sub) = v {
                    for sk in sub.keys() {
                        let p = format!("{top}.{sk}");
                        if validate_field(&p).is_ok() {
                            out.insert(p);
                        }
                    }
                }
            }
            if out.len() >= MAX_FIELD_KEYS {
                return out.into_iter().collect();
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_query_from_validated_parts() {
        let q = QuerySpec::new("AWS::EC2::Instance", None, None).unwrap();
        assert_eq!(
            q.sql(),
            "SELECT resourceId, resourceName, resourceType, accountId, awsRegion, \
             availabilityZone, resourceCreationTime, arn, tags, configuration \
             WHERE resourceType = 'AWS::EC2::Instance'"
        );
        let q = QuerySpec::new("AWS::S3::Bucket", Some("123456789012"), Some("eu-west-1")).unwrap();
        assert!(q
            .sql()
            .ends_with("resourceType = 'AWS::S3::Bucket' AND accountId = '123456789012' AND awsRegion = 'eu-west-1'"));
    }

    #[test]
    fn refuses_injection_shaped_input() {
        for t in [
            "AWS::EC2::Instance' OR '1'='1",
            "AWS::EC2::Instance;",
            "AWS::EC2",
            "AWS::EC2::Instance::X",
            "Custom::EC2::Thing",
            "AWS::EC2::Inst ance",
            "AWS::EC2::%",
            "",
            "AWS::::Instance",
        ] {
            assert!(QuerySpec::new(t, None, None).is_err(), "{t}");
        }
        for a in [
            "12345678901",
            "1234567890123",
            "12345678901a",
            "123456789012' --",
            "",
        ] {
            assert!(
                QuerySpec::new("AWS::EC2::Instance", Some(a), None).is_err(),
                "{a}"
            );
        }
        for r in ["eu-west-1'", "EU-WEST-1", "eu west 1", "x"] {
            assert!(
                QuerySpec::new("AWS::EC2::Instance", None, Some(r)).is_err(),
                "{r}"
            );
        }
    }

    #[test]
    fn validates_aggregator_names_and_fields() {
        assert!(validate_aggregator_name("org-aggregator_1").is_ok());
        for n in ["", "a b", "x'y", &"a".repeat(257)] {
            assert!(validate_aggregator_name(n).is_err(), "{n}");
        }
        assert!(validate_field("configuration.instanceType").is_ok());
        assert!(validate_field("configuration.state.name").is_ok());
        for f in [
            "configuration",
            "configuration.a.b.c",
            "tags.Name",
            "configuration.",
            "configuration.a-b",
            "configuration.a'b",
        ] {
            assert!(validate_field(f).is_err(), "{f}");
        }
        assert_eq!(CountGroup::parse("account_id"), Some(CountGroup::AccountId));
        assert_eq!(CountGroup::parse("ACCOUNT_ID"), None);
    }

    const ROW: &str = r#"{"resourceId":"i-0abc","resourceName":"web","resourceType":"AWS::EC2::Instance",
        "accountId":"111111111111","awsRegion":"eu-west-1","availabilityZone":"eu-west-1a",
        "resourceCreationTime":"2026-01-01T00:00:00.000Z","arn":"arn:aws:ec2:eu-west-1:111111111111:instance/i-0abc",
        "tags":[{"key":"Name","value":"web"},{"key":"Env","value":"dev"}],
        "configuration":{"instanceType":"t3.micro","state":{"name":"running","code":16},
        "securityGroups":[{"groupId":"sg-1"}],"bad-key":1}}"#;

    #[test]
    fn maps_a_query_result() {
        let r = InventoryRow::from_json(ROW).unwrap();
        assert_eq!(r.key.resource_id, "i-0abc");
        assert_eq!(r.key.account_id, "111111111111");
        assert_eq!(r.key.resource_name.as_deref(), Some("web"));
        assert_eq!(r.tags[1], ("Env".to_owned(), "dev".to_owned()));
        assert_eq!(
            r.project("configuration.instanceType").as_deref(),
            Some("t3.micro")
        );
        assert_eq!(r.project("configuration.state.code").as_deref(), Some("16"));
        assert_eq!(
            r.project("configuration.securityGroups").as_deref(),
            Some(r#"[{"groupId":"sg-1"}]"#)
        );
        assert_eq!(r.project("configuration.missing"), None);
        assert_eq!(r.as_item()["tags"]["Name"], "web");
        assert!(InventoryRow::from_json("[1]").is_none());
        assert!(InventoryRow::from_json("not json").is_none());
        assert!(InventoryRow::from_json(r#"{"resourceName":"x"}"#).is_none());
        let s =
            InventoryRow::from_json(r#"{"resourceId":"a","configuration":"{\"k\":1}"}"#).unwrap();
        assert_eq!(s.project("configuration.k").as_deref(), Some("1"));
    }

    #[test]
    fn offers_field_paths_one_level_deep() {
        let r = InventoryRow::from_json(ROW).unwrap();
        assert_eq!(
            field_keys([&r]),
            vec![
                "configuration.instanceType",
                "configuration.securityGroups",
                "configuration.state",
                "configuration.state.code",
                "configuration.state.name",
            ]
        );
    }

    #[test]
    fn long_cells_are_cut() {
        let long = "x".repeat(MAX_CELL_CHARS + 50);
        let r = InventoryRow::from_json(&format!(
            r#"{{"resourceId":"a","configuration":{{"k":"{long}"}}}}"#
        ))
        .unwrap();
        assert_eq!(
            r.project("configuration.k").unwrap().chars().count(),
            MAX_CELL_CHARS + 1
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod search_tests {
    use super::*;

    #[test]
    fn injection_like_input_is_rejected() {
        for bad in [
            "a' OR '1'='1",
            "x%",
            "x\\y",
            "a;DROP",
            "name\"",
            "SELECT * FROM",
            "a\nb",
            "a",
            "(x)",
        ] {
            assert!(validate_search(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn plain_text_builds_a_quoted_like_query() {
        let q = QuerySpec::search("web_01.prod", None, Some("123456789012"), None).unwrap();
        let sql = q.sql();
        assert!(sql.contains("resourceName LIKE '%web_01.prod%'"));
        assert!(sql.contains("accountId = '123456789012'"));
        assert!(!sql.contains("resourceType ="));
        assert_eq!(sql.matches('\'').count() % 2, 0);
        let t = QuerySpec::search("10.0.1.5", Some("AWS::EC2::Instance"), None, None).unwrap();
        assert!(t
            .sql()
            .contains("resourceType = 'AWS::EC2::Instance' AND ("));
    }

    #[test]
    fn display_name_falls_back_to_tag_then_id() {
        let tags = vec![("Name".to_owned(), "web".to_owned())];
        assert_eq!(display_name(Some("n"), &tags, "i-1"), "n");
        assert_eq!(display_name(None, &tags, "i-1"), "web");
        assert_eq!(display_name(Some(" "), &[], "i-1"), "i-1");
    }
}
