//! Generated AWS CLI profiles for IAM Identity Center (ADR-0019): input validation, profile names,
//! the diff against the existing profiles and the keys written. Pure: no I/O.
//!
//! Profiles use the inline SSO keys (`sso_start_url`, `sso_region`, `sso_account_id`,
//! `sso_role_name`), so `aws sso login --profile <name>` works without an `[sso-session]` section.
use crate::domain::inventory::validate_account_id;
use crate::domain::region::Region;
use crate::error::AppError;
use std::collections::BTreeSet;
use time::OffsetDateTime;

/// Keys written for each profile, in write order.
pub const PROFILE_KEYS: [&str; 6] = [
    "sso_start_url",
    "sso_region",
    "sso_account_id",
    "sso_role_name",
    "region",
    "output",
];
/// Keys read for the diff: the written keys and `sso_session`, which makes a profile a conflict.
pub const READ_KEYS: [&str; 7] = [
    "sso_start_url",
    "sso_region",
    "sso_account_id",
    "sso_role_name",
    "region",
    "output",
    "sso_session",
];
const SSO_SESSION_INDEX: usize = 6;
const ACCOUNT_INDEX: usize = 2;
/// Most accounts handled in one run (listing and manual input).
pub const MAX_ACCOUNTS: usize = 1000;
/// Longest profile name the app accepts elsewhere (`select_context`).
pub const MAX_PROFILE_NAME: usize = 128;
const MAX_URL: usize = 512;
const MAX_ACCOUNT_NAME: usize = 64;

/// A validated IAM Identity Center start URL: `https://`, a DNS host, an optional path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartUrl {
    url: String,
    host: String,
}

impl StartUrl {
    pub fn parse(input: &str) -> Result<Self, AppError> {
        let bad = || AppError::validation("The SSO start URL must be an https:// URL");
        if input.len() > MAX_URL || input.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(bad());
        }
        let rest = input.strip_prefix("https://").ok_or_else(bad)?;
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, path) = rest.split_at(end);
        let host_ok = !host.is_empty()
            && host.len() <= 253
            && host
                .split('.')
                .all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
            && host.contains('.');
        let path_ok = path
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '\\' | '<' | '>' | '`'));
        if !host_ok || !path_ok {
            return Err(bad());
        }
        Ok(Self {
            url: input.to_owned(),
            host: host.to_ascii_lowercase(),
        })
    }
    pub fn as_str(&self) -> &str {
        &self.url
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    /// True for the usual `https://<name>.awsapps.com/start` form and the dual-stack
    /// `https://ssoins-<id>.portal.<region>.app.aws` form. Other https URLs are allowed
    /// (custom start URLs) and the UI shows a warning.
    pub fn is_standard(&self) -> bool {
        let path = &self.url["https://".len() + self.host.len()..];
        (self.host.ends_with(".awsapps.com") && path.starts_with("/start"))
            || (self.host.starts_with("ssoins-") && self.host.ends_with(".app.aws"))
    }
}

/// Permission set (role) name: `^[\w+=,.@-]{1,64}$`, not starting with `-` (it goes into argv).
pub fn validate_role_name(s: &str) -> Result<(), AppError> {
    let ok = (1..=64).contains(&s.len())
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_+=,.@-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(AppError::validation(
            "The role name must be 1 to 64 letters, digits or + = , . @ _ -",
        ))
    }
}

/// A profile name the app writes: 1 to 128 characters, no whitespace, control characters,
/// brackets, comment or quote characters, and not starting with `-`.
pub fn validate_profile_name(s: &str) -> Result<(), AppError> {
    let ok = (1..=MAX_PROFILE_NAME).contains(&s.chars().count())
        && !s.starts_with('-')
        && s.chars().all(valid_name_char);
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid profile name"))
    }
}

fn valid_name_char(c: char) -> bool {
    !c.is_control() && !c.is_whitespace() && !"[]#;\"'`\\".contains(c)
}

/// The profile name for an account: its Organizations name with whitespace turned into `-` and
/// characters that cannot appear in a profile name dropped. Case and dashes are kept. Leading
/// dashes are removed (argv). Empty results fall back to the account ID.
pub fn profile_name_for(account_name: &str, account_id: &str) -> String {
    let mut out = String::new();
    for c in account_name.trim().chars() {
        if c.is_whitespace() {
            out.push('-');
        } else if valid_name_char(c) {
            out.push(c);
        }
    }
    let trimmed = out.trim_start_matches('-');
    let name: String = trimmed.chars().take(MAX_PROFILE_NAME - 13).collect();
    if name.is_empty() {
        account_id.to_owned()
    } else {
        name
    }
}

fn with_id(name: &str, id: &str) -> String {
    let suffix = format!("-{id}");
    if name.ends_with(&suffix) || name == id {
        name.to_owned()
    } else {
        format!("{name}{suffix}")
    }
}

/// One account from AWS Organizations or from the manual list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgAccount {
    pub id: String,
    pub name: String,
    /// `ACTIVE`, `SUSPENDED`, ... as AWS reports it. Manual entries are `ACTIVE`.
    pub status: String,
}

impl OrgAccount {
    pub fn is_active(&self) -> bool {
        self.status == "ACTIVE"
    }
}

/// Parse the manual fallback: one account per line, `<12-digit id> <name>`, separated by
/// whitespace, a comma, a semicolon or a tab. The name is optional (the ID is used then).
pub fn parse_manual_accounts(text: &str) -> Result<Vec<OrgAccount>, AppError> {
    let mut out: Vec<OrgAccount> = Vec::new();
    let mut seen = BTreeSet::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let line_err = |what: &str| AppError::validation(&format!("Line {}: {what}", i + 1));
        let (id, rest) = line.split_at(line.find([' ', '\t', ',', ';']).unwrap_or(line.len()));
        validate_account_id(id).map_err(|_| line_err("expected a 12-digit account ID first"))?;
        let name = rest.trim_start_matches([' ', '\t', ',', ';']).trim();
        if name.chars().count() > MAX_ACCOUNT_NAME || name.chars().any(char::is_control) {
            return Err(line_err("the account name is too long or invalid"));
        }
        if !seen.insert(id.to_owned()) {
            return Err(line_err("this account ID is listed twice"));
        }
        out.push(OrgAccount {
            id: id.to_owned(),
            name: if name.is_empty() { id } else { name }.to_owned(),
            status: "ACTIVE".to_owned(),
        });
        if out.len() > MAX_ACCOUNTS {
            return Err(AppError::validation("At most 1000 accounts"));
        }
    }
    if out.is_empty() {
        return Err(AppError::validation(
            "Enter at least one line: account ID and account name",
        ));
    }
    Ok(out)
}

/// The validated input of the Create config file form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsoSetup {
    start_url: StartUrl,
    sso_region: Region,
    region: Region,
    role_name: String,
    org_account_id: String,
    org_profile: String,
}

impl SsoSetup {
    pub fn new(
        start_url: &str,
        sso_region: &str,
        region: &str,
        role_name: &str,
        org_account_id: &str,
        org_profile: &str,
    ) -> Result<Self, AppError> {
        let start_url = StartUrl::parse(start_url)?;
        let sso_region =
            Region::parse(sso_region).map_err(|_| AppError::validation("Invalid SSO region"))?;
        let region =
            Region::parse(region).map_err(|_| AppError::validation("Invalid default region"))?;
        validate_role_name(role_name)?;
        validate_account_id(org_account_id)
            .map_err(|_| AppError::validation("The Organizations account ID must be 12 digits"))?;
        validate_profile_name(org_profile)
            .map_err(|_| AppError::validation("Invalid Organizations account profile name"))?;
        Ok(Self {
            start_url,
            sso_region,
            region,
            role_name: role_name.to_owned(),
            org_account_id: org_account_id.to_owned(),
            org_profile: org_profile.to_owned(),
        })
    }
    pub fn start_url(&self) -> &StartUrl {
        &self.start_url
    }
    pub fn region(&self) -> &Region {
        &self.region
    }
    pub fn sso_region(&self) -> &Region {
        &self.sso_region
    }
    pub fn role_name(&self) -> &str {
        &self.role_name
    }
    pub fn org_account_id(&self) -> &str {
        &self.org_account_id
    }
    pub fn org_profile(&self) -> &str {
        &self.org_profile
    }
    /// What the listed accounts depend on. A change means the accounts must be listed again.
    pub fn same_source(&self, other: &Self) -> bool {
        self.start_url == other.start_url
            && self.sso_region == other.sso_region
            && self.org_account_id == other.org_account_id
    }
    /// The six values of a profile for `account_id`, in `PROFILE_KEYS` order.
    pub fn values_for(&self, account_id: &str) -> [String; 6] {
        [
            self.start_url.as_str().to_owned(),
            self.sso_region.as_str().to_owned(),
            account_id.to_owned(),
            self.role_name.clone(),
            self.region.as_str().to_owned(),
            "json".to_owned(),
        ]
    }
}

/// Values of `READ_KEYS` for one existing profile (`None` when unset).
pub type ExistingValues = Vec<Option<String>>;

/// What a write would do to one profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStatus {
    New,
    Update,
    Unchanged,
    /// The profile exists and cannot be updated safely (it uses `sso_session`, or belongs to
    /// another account). Never written.
    Conflict,
    /// The account is not ACTIVE. Not written unless inactive accounts are included.
    Skipped,
}

impl RowStatus {
    pub fn writable(self) -> bool {
        matches!(self, Self::New | Self::Update)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedProfile {
    pub name: String,
    pub account_id: String,
    pub account_name: String,
    pub account_status: String,
    pub status: RowStatus,
    /// Keys `aws configure set` will write: all six for a new profile, the differing ones for
    /// an update, none otherwise.
    pub keys: Vec<&'static str>,
    /// Fixed explanation for Conflict and Skipped rows.
    pub note: Option<&'static str>,
}

/// Names before the diff: the account name, and `-<account id>` added to the second and later
/// accounts that share a name. Same order as `accounts`.
pub fn candidate_names(accounts: &[OrgAccount]) -> Vec<String> {
    let mut used = BTreeSet::new();
    accounts
        .iter()
        .map(|a| {
            let base = profile_name_for(&a.name, &a.id);
            let name = if used.contains(&base) {
                with_id(&base, &a.id)
            } else {
                base
            };
            used.insert(name.clone());
            name
        })
        .collect()
}

/// An existing profile with `name` that is not this account's (another `sso_account_id`, or none)
/// moves the account to `<name>-<account id>`. Returns the final name.
pub fn avoid_foreign(name: &str, account_id: &str, existing: Option<&ExistingValues>) -> String {
    match existing {
        Some(v) if v.get(ACCOUNT_INDEX).cloned().flatten().as_deref() != Some(account_id) => {
            with_id(name, account_id)
        }
        _ => name.to_owned(),
    }
}

/// Diff of one profile against what the config holds now.
pub fn plan_row(
    setup: &SsoSetup,
    name: &str,
    account: &OrgAccount,
    existing: Option<&ExistingValues>,
    include_inactive: bool,
) -> PlannedProfile {
    let desired = setup.values_for(&account.id);
    let row = |status, keys: Vec<&'static str>, note| PlannedProfile {
        name: name.to_owned(),
        account_id: account.id.clone(),
        account_name: account.name.clone(),
        account_status: account.status.clone(),
        status,
        keys,
        note,
    };
    if !account.is_active() && !include_inactive {
        return row(
            RowStatus::Skipped,
            Vec::new(),
            Some("Account is not active"),
        );
    }
    let Some(have) = existing else {
        return row(RowStatus::New, PROFILE_KEYS.to_vec(), None);
    };
    let get = |i: usize| have.get(i).cloned().flatten();
    if get(SSO_SESSION_INDEX).is_some() {
        return row(
            RowStatus::Conflict,
            Vec::new(),
            Some("Profile uses sso_session; edit it by hand or remove it first"),
        );
    }
    if get(ACCOUNT_INDEX).as_deref() != Some(account.id.as_str()) {
        return row(
            RowStatus::Conflict,
            Vec::new(),
            Some("A profile with this name belongs to another account"),
        );
    }
    let keys: Vec<&'static str> = PROFILE_KEYS
        .iter()
        .zip(desired.iter())
        .enumerate()
        .filter(|(i, (_, want))| get(*i).as_deref() != Some(want.as_str()))
        .map(|(_, (k, _))| *k)
        .collect();
    if keys.is_empty() {
        row(RowStatus::Unchanged, keys, None)
    } else {
        row(RowStatus::Update, keys, None)
    }
}

/// `aws configure set <key> <value> --profile <name>` for each key of a row, in order.
pub fn set_commands(setup: &SsoSetup, row: &PlannedProfile) -> Vec<(&'static str, String)> {
    let values = setup.values_for(&row.account_id);
    PROFILE_KEYS
        .iter()
        .zip(values)
        .filter(|(k, _)| row.keys.contains(k))
        .map(|(k, v)| (*k, v))
        .collect()
}

/// The argument vector of one `configure set` call.
pub fn set_argv(profile: &str, key: &str, value: &str) -> Vec<String> {
    ["configure", "set", key, value, "--profile", profile]
        .map(str::to_owned)
        .to_vec()
}

/// UTC timestamp of a backup file name: `20261210T093000Z`.
pub fn backup_stamp(t: OffsetDateTime) -> String {
    let t = t.to_offset(time::UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// Suffix added to the config path for a backup.
pub fn backup_suffix(stamp: &str) -> String {
    format!(".spiceconex-backup-{stamp}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> SsoSetup {
        SsoSetup::new(
            "https://example.awsapps.com/start",
            "eu-west-1",
            "eu-west-1",
            "AWSAdministratorAccess",
            "111111111111",
            "org-root",
        )
        .unwrap_or_else(|e| panic!("{e:?}"))
    }
    fn acct(id: &str, name: &str, status: &str) -> OrgAccount {
        OrgAccount {
            id: id.to_owned(),
            name: name.to_owned(),
            status: status.to_owned(),
        }
    }
    fn existing(vals: [Option<&str>; 7]) -> ExistingValues {
        vals.iter().map(|v| v.map(str::to_owned)).collect()
    }

    #[test]
    fn start_url_rules() {
        let u = StartUrl::parse("https://my-org.awsapps.com/start/#").ok();
        assert!(u.as_ref().is_some_and(StartUrl::is_standard));
        assert_eq!(
            u.map(|u| u.host().to_owned()).as_deref(),
            Some("my-org.awsapps.com")
        );
        let custom = StartUrl::parse("https://sso.example.com/start").ok();
        assert!(custom.is_some_and(|u| !u.is_standard()));
        for bad in [
            "http://x.awsapps.com/start",
            "https://",
            "https:///start",
            "https://x.awsapps.com/st art",
            "https://user@x.awsapps.com/start",
            "https://x.awsapps.com:8443/start",
            "https://x..com/start",
            "https://localhost/start",
            "ftp://x.awsapps.com",
            "https://x.awsapps.com/\"start",
        ] {
            assert!(StartUrl::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn role_account_region_and_profile_validation() {
        assert!(validate_role_name("AWSAdministratorAccess").is_ok());
        assert!(validate_role_name("a+b=c,d.e@f_g-h").is_ok());
        for bad in ["", "-x", "has space", "a/b", &"x".repeat(65)] {
            assert!(validate_role_name(bad).is_err(), "{bad}");
        }
        let ok = |sso: &str, reg: &str, acct: &str, prof: &str| {
            SsoSetup::new("https://a.awsapps.com/start", sso, reg, "R", acct, prof).is_ok()
        };
        assert!(ok("eu-west-1", "us-east-1", "123456789012", "Org-Main"));
        assert!(!ok("EU-west-1", "us-east-1", "123456789012", "p"));
        assert!(!ok("eu-west-1", "nowhere", "123456789012", "p"));
        assert!(!ok("eu-west-1", "us-east-1", "12345678901", "p"));
        assert!(!ok("eu-west-1", "us-east-1", "12345678901a", "p"));
        assert!(!ok("eu-west-1", "us-east-1", "123456789012", "-p"));
        assert!(!ok("eu-west-1", "us-east-1", "123456789012", "a b"));
        assert!(!ok("eu-west-1", "us-east-1", "123456789012", "a]b"));
    }

    #[test]
    fn names_keep_case_and_dashes_and_turn_spaces_into_dashes() {
        assert_eq!(
            profile_name_for("w-sdlc-pre-cc-ibcom-platform", "1"),
            "w-sdlc-pre-cc-ibcom-platform"
        );
        assert_eq!(profile_name_for("Shared Services", "1"), "Shared-Services");
        assert_eq!(profile_name_for("  Log  Archive ", "1"), "Log--Archive");
        assert_eq!(profile_name_for("a[b]#c;d\"e'f", "1"), "abcdef");
        assert_eq!(profile_name_for("--Prod", "1"), "Prod");
        assert_eq!(profile_name_for("[]#", "222222222222"), "222222222222");
        assert!(profile_name_for(&"x".repeat(300), "1").len() <= MAX_PROFILE_NAME - 13);
    }

    #[test]
    fn shared_names_get_the_account_id_on_the_second() {
        let accounts = [
            acct("111111111111", "Sandbox", "ACTIVE"),
            acct("222222222222", "Sandbox", "ACTIVE"),
            acct("333333333333", "Sandbox", "ACTIVE"),
            acct("444444444444", "Prod", "ACTIVE"),
        ];
        assert_eq!(
            candidate_names(&accounts),
            [
                "Sandbox",
                "Sandbox-222222222222",
                "Sandbox-333333333333",
                "Prod"
            ]
        );
    }

    #[test]
    fn a_foreign_existing_profile_moves_the_name() {
        let mine = existing([None, None, Some("444444444444"), None, None, None, None]);
        let other = existing([None, None, Some("999999999999"), None, None, None, None]);
        let static_profile = existing([None; 7]);
        assert_eq!(avoid_foreign("Prod", "444444444444", Some(&mine)), "Prod");
        assert_eq!(
            avoid_foreign("Prod", "444444444444", Some(&other)),
            "Prod-444444444444"
        );
        assert_eq!(
            avoid_foreign("Prod", "444444444444", Some(&static_profile)),
            "Prod-444444444444"
        );
        assert_eq!(avoid_foreign("Prod", "444444444444", None), "Prod");
    }

    #[test]
    fn diff_marks_new_update_unchanged_conflict_and_skipped() {
        let s = setup();
        let a = acct("222222222222", "Dev", "ACTIVE");
        let new = plan_row(&s, "Dev", &a, None, false);
        assert_eq!((new.status, new.keys.len()), (RowStatus::New, 6));
        let same = existing([
            Some("https://example.awsapps.com/start"),
            Some("eu-west-1"),
            Some("222222222222"),
            Some("AWSAdministratorAccess"),
            Some("eu-west-1"),
            Some("json"),
            None,
        ]);
        assert_eq!(
            plan_row(&s, "Dev", &a, Some(&same), false).status,
            RowStatus::Unchanged
        );
        let mut changed = same.clone();
        changed[3] = Some("ReadOnly".to_owned());
        changed[5] = None;
        let up = plan_row(&s, "Dev", &a, Some(&changed), false);
        assert_eq!(up.status, RowStatus::Update);
        assert_eq!(up.keys, ["sso_role_name", "output"]);
        let mut session = same.clone();
        session[6] = Some("corp".to_owned());
        assert_eq!(
            plan_row(&s, "Dev", &a, Some(&session), false).status,
            RowStatus::Conflict
        );
        let mut foreign = same;
        foreign[2] = Some("999999999999".to_owned());
        assert_eq!(
            plan_row(&s, "Dev", &a, Some(&foreign), false).status,
            RowStatus::Conflict
        );
        let sus = acct("333333333333", "Old", "SUSPENDED");
        assert_eq!(
            plan_row(&s, "Old", &sus, None, false).status,
            RowStatus::Skipped
        );
        assert_eq!(plan_row(&s, "Old", &sus, None, true).status, RowStatus::New);
    }

    #[test]
    fn set_commands_and_argv() {
        let s = setup();
        let a = acct("222222222222", "Dev", "ACTIVE");
        let row = plan_row(&s, "Dev", &a, None, false);
        let cmds = set_commands(&s, &row);
        assert_eq!(
            cmds,
            [
                (
                    "sso_start_url",
                    "https://example.awsapps.com/start".to_owned()
                ),
                ("sso_region", "eu-west-1".to_owned()),
                ("sso_account_id", "222222222222".to_owned()),
                ("sso_role_name", "AWSAdministratorAccess".to_owned()),
                ("region", "eu-west-1".to_owned()),
                ("output", "json".to_owned()),
            ]
        );
        assert_eq!(
            set_argv("Dev", "sso_region", "eu-west-1"),
            [
                "configure",
                "set",
                "sso_region",
                "eu-west-1",
                "--profile",
                "Dev"
            ]
        );
        assert!(!PROFILE_KEYS.contains(&"sso_session"));
    }

    #[test]
    fn manual_accounts() {
        let got = parse_manual_accounts(
            "111111111111 Shared Services\n\n222222222222,Prod\n333333333333\t Dev \n444444444444\n",
        )
        .unwrap_or_default();
        let names: Vec<&str> = got.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Shared Services", "Prod", "Dev", "444444444444"]);
        assert!(got.iter().all(OrgAccount::is_active));
        assert!(parse_manual_accounts("").is_err());
        assert!(parse_manual_accounts("12345 x").is_err());
        assert!(parse_manual_accounts("111111111111 a\n111111111111 b").is_err());
        let e = parse_manual_accounts("111111111111 a\nbad line").err();
        assert!(e.is_some_and(|e| e.user_message.starts_with("Line 2")));
    }

    #[test]
    fn backup_names() {
        let t = OffsetDateTime::from_unix_timestamp(1_796_895_000)
            .unwrap_or(OffsetDateTime::UNIX_EPOCH);
        let stamp = backup_stamp(t);
        assert_eq!(stamp.len(), 16);
        assert!(stamp.ends_with('Z') && stamp.as_bytes()[8] == b'T');
        assert_eq!(backup_suffix("X"), ".spiceconex-backup-X");
    }
}
