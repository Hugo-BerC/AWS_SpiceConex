//! DynamoDB tables of the context (read-only). Plain data, every text is untrusted.
use crate::error::AppError;

/// Tables described for the list, at most. A longer list shows the rest by name only.
pub const MAX_DESCRIBED_TABLES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableIndex {
    pub name: String,
    /// `pk (HASH), sk (RANGE)`.
    pub keys: String,
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DynamoTable {
    pub name: String,
    pub arn: Option<String>,
    pub status: String,
    pub item_count: Option<i64>,
    pub size_bytes: Option<i64>,
    /// `PAY_PER_REQUEST` (on-demand) or `PROVISIONED`.
    pub billing_mode: String,
    pub read_capacity: Option<i64>,
    pub write_capacity: Option<i64>,
    pub table_class: Option<String>,
    pub keys: String,
    pub gsis: Vec<TableIndex>,
    pub lsis: Vec<TableIndex>,
    /// The stream view type when a stream is enabled.
    pub stream: Option<String>,
    /// `AWS owned key` when no SSE description is returned, else the SSE type and status.
    pub encryption: String,
    pub deletion_protection: bool,
    /// `region (status)` per global table replica.
    pub replicas: Vec<String>,
    pub created: Option<String>,
}

/// TTL, point-in-time recovery and tags of one table; a refused part is a note.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableExtras {
    pub ttl: Option<String>,
    pub pitr: Option<String>,
    pub tags: Vec<String>,
    pub notes: Vec<String>,
}

/// The detail adds TTL, point-in-time recovery and tags; a refused part is a note.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DynamoTableDetail {
    pub table: DynamoTable,
    pub ttl: Option<String>,
    pub pitr: Option<String>,
    pub tags: Vec<String>,
    pub notes: Vec<String>,
}

/// A table name: 3 to 255 of `a-z A-Z 0-9 _ - .` (DynamoDB naming rules).
pub fn validate_table_name(name: &str) -> Result<(), AppError> {
    let ok = (3..=255).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid DynamoDB table name"))
    }
}

impl DynamoTable {
    /// Fixed texts for tables that need a look.
    pub fn problems(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.status != "ACTIVE" {
            out.push("Table is not ACTIVE");
        }
        if !self.deletion_protection {
            out.push("Deletion protection is off");
        }
        if self
            .gsis
            .iter()
            .any(|g| g.status.as_deref().is_some_and(|s| s != "ACTIVE"))
        {
            out.push("An index is not ACTIVE");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn table_names_follow_the_naming_rules() {
        assert!(validate_table_name("orders.v2-prod_1").is_ok());
        assert!(validate_table_name("ab").is_err());
        assert!(validate_table_name("a b c").is_err());
        assert!(validate_table_name(&"a".repeat(256)).is_err());
    }

    #[test]
    fn problems_name_state_protection_and_indexes() {
        let t = DynamoTable {
            status: "ACTIVE".into(),
            deletion_protection: true,
            ..DynamoTable::default()
        };
        assert!(t.problems().is_empty());
        let bad = DynamoTable {
            status: "UPDATING".into(),
            gsis: vec![TableIndex {
                status: Some("CREATING".into()),
                ..TableIndex::default()
            }],
            ..DynamoTable::default()
        };
        assert_eq!(bad.problems().len(), 3);
    }
}
