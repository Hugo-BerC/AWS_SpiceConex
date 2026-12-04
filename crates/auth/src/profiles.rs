//! Minimal parser of the AWS CLI config file. Reads only the file it is given.
use core::ports::{ProfileInfo, ProfileKind};

/// Discover profiles in the text of an AWS CLI `config` file.
/// Sections other than `[default]` and `[profile NAME]` are ignored.
pub fn parse_profiles(text: &str) -> Vec<ProfileInfo> {
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let inner = inner.trim();
            let name = if inner == "default" {
                Some("default")
            } else {
                inner.strip_prefix("profile ").map(str::trim)
            };
            match name {
                Some(n) if !n.is_empty() => sections.push((n.to_owned(), Vec::new())),
                _ => sections.push((String::new(), Vec::new())),
            }
        } else if let (Some((key, _)), Some(last)) = (line.split_once('='), sections.last_mut()) {
            last.1.push(key.trim().to_ascii_lowercase());
        }
    }
    sections
        .into_iter()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, keys)| ProfileInfo {
            kind: kind_of(&keys),
            name,
        })
        .collect()
}

fn kind_of(keys: &[String]) -> ProfileKind {
    let has = |k: &str| keys.iter().any(|x| x == k);
    if has("mfa_serial") {
        ProfileKind::MfaUnsupported
    } else if has("sso_session") || has("sso_start_url") {
        ProfileKind::Sso
    } else if has("role_arn") {
        ProfileKind::Role
    } else if has("credential_process") {
        ProfileKind::Process
    } else {
        ProfileKind::Static
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "\
[default]
region = us-east-1

[profile sso-dev]
sso_session = corp
sso_account_id = 123456789012

[sso-session corp]
sso_start_url = https://example.invalid/start

[profile role-a]
role_arn = arn:aws:iam::123456789012:role/Dev
source_profile = sso-dev

[profile proc]
credential_process = fake-tool

[profile mfa]
role_arn = arn:aws:iam::123456789012:role/Dev
mfa_serial = arn:aws:iam::123456789012:mfa/me
";

    #[test]
    fn discovers_kinds_and_skips_sso_session_sections() {
        let got: Vec<(String, ProfileKind)> = parse_profiles(CONFIG)
            .into_iter()
            .map(|p| (p.name, p.kind))
            .collect();
        assert_eq!(
            got,
            vec![
                ("default".to_owned(), ProfileKind::Static),
                ("sso-dev".to_owned(), ProfileKind::Sso),
                ("role-a".to_owned(), ProfileKind::Role),
                ("proc".to_owned(), ProfileKind::Process),
                ("mfa".to_owned(), ProfileKind::MfaUnsupported),
            ]
        );
    }
}
