//! Region and profile-name validation at the domain boundary.
use crate::error::AppError;
use serde::Serialize;
use std::fmt;

const MAX_REGION_LEN: usize = 32;

/// A validated AWS region code, `^[a-z]{2}(-[a-z]+)+-[0-9]$`, at most 32 characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Region(String);

impl Region {
    pub fn parse(input: &str) -> Result<Self, AppError> {
        if input.len() > MAX_REGION_LEN || !is_region(input) {
            return Err(AppError::validation("Invalid region"));
        }
        Ok(Self(input.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Region {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_region(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() < 3 {
        return false;
    }
    let lower = |p: &str| !p.is_empty() && p.bytes().all(|c| c.is_ascii_lowercase());
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    let middle = &parts[1..parts.len() - 1];
    first.len() == 2
        && lower(first)
        && middle.iter().all(|p| lower(p))
        && last.len() == 1
        && last.as_bytes()[0].is_ascii_digit()
}

/// A profile name that is a member of the discovered profile list.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ProfileName(String);

impl ProfileName {
    /// Membership check, not a pattern check.
    pub fn from_discovered(name: &str, discovered: &[String]) -> Result<Self, AppError> {
        if discovered.iter().any(|p| p == name) {
            Ok(Self(name.to_owned()))
        } else {
            Err(AppError::validation("Unknown profile"))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProfileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_validator_5_cases() {
        assert!(Region::parse("us-east-1").is_ok());
        assert!(Region::parse("ap-southeast-2").is_ok());
        assert!(Region::parse("us-east").is_err());
        assert!(Region::parse("US-EAST-1").is_err());
        assert!(Region::parse("").is_err());
        let long = format!("us-{}-1", "a".repeat(59));
        assert_eq!(long.len(), 64);
        assert!(Region::parse(&long).is_err());
    }

    #[test]
    fn profile_by_membership() {
        let list = vec!["dev".to_owned(), "prod".to_owned()];
        assert!(ProfileName::from_discovered("dev", &list).is_ok());
        assert!(ProfileName::from_discovered("Dev", &list).is_err());
        assert!(ProfileName::from_discovered("", &list).is_err());
    }
}
