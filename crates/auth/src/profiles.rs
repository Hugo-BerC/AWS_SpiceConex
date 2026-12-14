//! Minimal parser of the AWS CLI config file. Reads only the file it is given and keeps key names
//! only, never values, so nothing secret can reach a report.
use core::ports::{ProfileInfo, ProfileKind, SkipReason, SkippedSection};

/// Longest profile name the UI contract accepts (`select_context`).
const MAX_NAME: usize = 128;
/// Longest header text kept for display, and most skipped sections reported.
const MAX_HEADER: usize = 64;
const MAX_SKIPPED: usize = 50;

/// Profiles found in a config file and the sections that were not offered as profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedConfig {
    pub profiles: Vec<ProfileInfo>,
    pub skipped: Vec<SkippedSection>,
}

/// Discover profiles in the text of an AWS CLI `config` file.
pub fn parse_profiles(text: &str) -> Vec<ProfileInfo> {
    parse_config(text).profiles
}

enum Current {
    None,
    Profile(usize),
}

/// Parse the text of an AWS CLI `config` file. Accepts LF, CRLF and CR line ends, a UTF-8 byte order
/// mark, tabs in headers and a comment after a header. A name defined twice (for example `[default]`
/// and `[profile default]`) is one profile with the keys of both, as in the CLI.
pub fn parse_config(text: &str) -> ParsedConfig {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut entries: Vec<(String, Vec<String>)> = Vec::new();
    let mut skipped: Vec<SkippedSection> = Vec::new();
    let mut current = Current::None;
    let mut skip = |line: &str, reason: SkipReason| {
        if skipped.len() < MAX_SKIPPED {
            skipped.push(SkippedSection {
                header: display_header(line),
                reason,
            });
        }
    };
    for raw in text.split(['\n', '\r']) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            current = Current::None;
            match parse_header(line) {
                Ok(name) => {
                    let idx = entries.iter().position(|(n, _)| *n == name);
                    current = Current::Profile(idx.unwrap_or_else(|| {
                        entries.push((name, Vec::new()));
                        entries.len() - 1
                    }));
                }
                Err(reason) => skip(line, reason),
            }
        } else if let (Some((key, _)), Current::Profile(i)) = (line.split_once('='), &current) {
            entries[*i].1.push(key.trim().to_ascii_lowercase());
        }
    }
    ParsedConfig {
        profiles: entries
            .into_iter()
            .map(|(name, keys)| ProfileInfo {
                kind: kind_of(&keys),
                name,
            })
            .collect(),
        skipped,
    }
}

/// The profile name of a header line, or the reason it is not a profile.
fn parse_header(line: &str) -> Result<String, SkipReason> {
    let Some(close) = line.find(']') else {
        return Err(SkipReason::MalformedHeader);
    };
    let after = line[close + 1..].trim();
    if !after.is_empty() && !after.starts_with('#') && !after.starts_with(';') {
        return Err(SkipReason::MalformedHeader);
    }
    let inner = line[1..close].trim();
    let word_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
    let (word, rest) = inner.split_at(word_end);
    let rest = rest.trim();
    match word {
        "default" if rest.is_empty() => Ok("default".to_owned()),
        "profile"
            if rest.len() <= MAX_NAME
                && !rest.is_empty()
                && !rest.chars().any(char::is_control) =>
        {
            Ok(rest.to_owned())
        }
        "profile" => Err(SkipReason::InvalidName),
        "sso-session" => Err(SkipReason::SsoSession),
        "services" => Err(SkipReason::Services),
        _ => Err(SkipReason::UnknownSection),
    }
}

fn display_header(line: &str) -> String {
    line.chars()
        .filter(|c| !c.is_control())
        .take(MAX_HEADER)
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

    const SSO_LEGACY: &str = "[profile legacy]\nsso_start_url = https://example.invalid/s\nsso_region = us-east-1\nsso_account_id = 123456789012\nsso_role_name = Dev\n";

    fn names(text: &str) -> Vec<String> {
        parse_profiles(text).into_iter().map(|p| p.name).collect()
    }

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
        let skipped = parse_config(CONFIG).skipped;
        assert_eq!(
            skipped,
            vec![SkippedSection {
                header: "[sso-session corp]".to_owned(),
                reason: SkipReason::SsoSession
            }]
        );
    }

    #[test]
    fn legacy_inline_sso_profile_is_sso() {
        let p = parse_profiles(SSO_LEGACY);
        assert_eq!(p.len(), 1);
        assert_eq!(
            (p[0].name.as_str(), p[0].kind),
            ("legacy", ProfileKind::Sso)
        );
    }

    #[test]
    fn line_ends_lf_crlf_and_cr_give_the_same_result() {
        let lf = parse_config(CONFIG);
        assert_eq!(parse_config(&CONFIG.replace('\n', "\r\n")), lf);
        assert_eq!(parse_config(&CONFIG.replace('\n', "\r")), lf);
        assert_eq!(lf.profiles.len(), 5);
    }

    #[test]
    fn byte_order_mark_does_not_hide_the_first_section() {
        let text = format!("\u{feff}{CONFIG}");
        assert_eq!(parse_config(&text), parse_config(CONFIG));
        assert_eq!(names("\u{feff}[default]\nregion = x\n"), ["default"]);
    }

    #[test]
    fn header_whitespace_comments_and_indentation() {
        assert_eq!(names("[profile a] # note\nregion = x\n"), ["a"]);
        assert_eq!(names("[profile a] ; note\n"), ["a"]);
        assert_eq!(names("[profile\ta]\n"), ["a"]);
        assert_eq!(names("[  profile    a  ]\n"), ["a"]);
        assert_eq!(names("  [profile a]\n  sso_session = c\n"), ["a"]);
        assert_eq!(
            parse_profiles("  [profile a]\n  sso_session = c\n")[0].kind,
            ProfileKind::Sso
        );
        assert_eq!(names("# c\n; c\n\n[profile a]\n"), ["a"]);
    }

    #[test]
    fn keys_and_values_with_comments_and_quotes_do_not_change_kind() {
        let p = parse_profiles("[profile a]\nSSO_Session = \"c\" # note\nregion=us-east-1\n");
        assert_eq!(p[0].kind, ProfileKind::Sso);
        let q = parse_profiles("[profile b]\nrole_arn=arn:aws:iam::123456789012:role/Dev\n");
        assert_eq!(q[0].kind, ProfileKind::Role);
    }

    #[test]
    fn default_and_profile_default_are_one_profile_with_both_key_sets() {
        let p = parse_profiles("[default]\nregion = x\n[profile default]\nsso_session = c\n");
        assert_eq!(p.len(), 1);
        assert_eq!(
            (p[0].name.as_str(), p[0].kind),
            ("default", ProfileKind::Sso)
        );
    }

    #[test]
    fn names_are_case_sensitive_and_header_keyword_is_exact() {
        assert_eq!(names("[profile Dev]\n[profile dev]\n"), ["Dev", "dev"]);
        let c = parse_config("[Profile a]\n[DEFAULT]\n");
        assert!(c.profiles.is_empty());
        assert_eq!(c.skipped.len(), 2);
        assert!(c
            .skipped
            .iter()
            .all(|s| s.reason == SkipReason::UnknownSection));
    }

    #[test]
    fn credentials_file_style_bare_header_is_skipped_as_unknown_section() {
        let c = parse_config("[myprofile]\naws_access_key_id = x\n[profile ok]\nregion = x\n");
        assert_eq!(names("[profile ok]\n"), ["ok"]);
        assert_eq!(c.profiles.len(), 1);
        assert_eq!(
            c.skipped,
            vec![SkippedSection {
                header: "[myprofile]".to_owned(),
                reason: SkipReason::UnknownSection
            }]
        );
    }

    #[test]
    fn skipped_sections_name_their_reason() {
        let c = parse_config(
            "[services s]\nec2 = \nx = y\n[profile]\nsso_session = c\n[profile a] junk\n[profile b\n[weird thing]\n[profile ok]\nregion = x\n",
        );
        let got: Vec<(&str, SkipReason)> = c
            .skipped
            .iter()
            .map(|s| (s.header.as_str(), s.reason))
            .collect();
        assert_eq!(
            got,
            vec![
                ("[services s]", SkipReason::Services),
                ("[profile]", SkipReason::InvalidName),
                ("[profile a] junk", SkipReason::MalformedHeader),
                ("[profile b", SkipReason::MalformedHeader),
                ("[weird thing]", SkipReason::UnknownSection),
            ]
        );
        assert_eq!(names("[profile ok]\n"), ["ok"]);
        assert_eq!(c.profiles.len(), 1);
    }

    #[test]
    fn keys_of_a_skipped_section_do_not_leak_into_the_previous_profile() {
        let p = parse_profiles("[profile a]\nregion = x\n[sso-session s]\nsso_start_url = u\n");
        assert_eq!(p[0].kind, ProfileKind::Static);
    }

    #[test]
    fn report_keeps_no_values_and_bounds_its_size() {
        let mut text = String::new();
        for i in 0..80 {
            text.push_str(&format!("[bad{i}]\nsecret = AKIACANARY0000000001\n"));
        }
        text.push_str("[profile a]\naws_secret_access_key = canary-secret-access-key-0001\n");
        let c = parse_config(&text);
        assert_eq!(c.skipped.len(), MAX_SKIPPED);
        let dump = format!("{c:?}");
        assert!(!dump.contains("AKIACANARY") && !dump.contains("canary-secret"));
        let long = parse_config(&format!("[{}]\n", "x".repeat(500)));
        assert_eq!(long.skipped[0].header.chars().count(), MAX_HEADER);
    }

    #[test]
    fn key_before_any_section_and_empty_input() {
        assert!(parse_config("region = x\n").profiles.is_empty());
        assert_eq!(
            parse_config(""),
            ParsedConfig {
                profiles: vec![],
                skipped: vec![]
            }
        );
    }

    #[test]
    fn many_profiles_with_long_names_and_sso_sessions_keep_name_and_kind() {
        let long = "corp-production-AdministratorAccess-123456789012-eu-west-1";
        let mut text =
            String::from("[sso-session corp]\nsso_start_url = https://example.invalid/s\n");
        for i in 0..40 {
            text.push_str(&format!(
                "\n[profile {long}-{i}]\nsso_session = corp\nsso_account_id = 123456789012\n"
            ));
        }
        text.push_str("\n[profile 123456789012]\nrole_arn = arn:aws:iam::123456789012:role/A\n");
        let got = parse_profiles(&text);
        assert_eq!(got.len(), 41);
        assert_eq!(got[7].name, format!("{long}-7"));
        assert!(got[..40].iter().all(|p| p.kind == ProfileKind::Sso));
        assert_eq!(
            (got[40].name.as_str(), got[40].kind),
            ("123456789012", ProfileKind::Role)
        );
    }
}
