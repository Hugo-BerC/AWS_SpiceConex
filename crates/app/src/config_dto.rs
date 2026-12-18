//! Display and input structs of Create config file (ADR-0019). Account names come from AWS or
//! the user and go through `redact` here.
use serde::{Deserialize, Serialize};
use spice_core::domain::config_gen::{PlannedProfile, RowStatus, SsoSetup};
use spice_core::error::AppError;
use spice_core::redact::redact;
use spice_core::services::config_setup::{Preview, WriteOutcome};
use ts_rs::TS;

/// The form. Every field is validated by `SsoSetup::new`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConfigSetupInput {
    pub start_url: String,
    pub sso_region: String,
    /// Default region written to every profile.
    pub region: String,
    /// Permission set name, for example `AWSAdministratorAccess`.
    pub role_name: String,
    /// Management or delegated administrator account that lists the accounts.
    pub org_account_id: String,
    /// Profile name for that account (its account name in Organizations).
    pub org_profile: String,
}

impl ConfigSetupInput {
    pub fn setup(&self) -> Result<SsoSetup, AppError> {
        SsoSetup::new(
            &self.start_url,
            &self.sso_region,
            &self.region,
            &self.role_name,
            &self.org_account_id,
            &self.org_profile,
        )
    }
}

/// Shown when the start URL is not the usual `https://<name>.awsapps.com/start`.
pub const CUSTOM_URL_WARNING: &str =
    "This is not a usual https://<name>.awsapps.com/start URL. Check it before writing profiles.";

fn url_warning(setup: &SsoSetup) -> Option<String> {
    (!setup.start_url().is_standard()).then(|| CUSTOM_URL_WARNING.to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConfigDiscoverDto {
    pub accounts: u32,
    /// The Organizations account profile was created or updated before signing in.
    pub org_profile_written: bool,
    pub backup_path: Option<String>,
    pub start_url_warning: Option<String>,
}

impl ConfigDiscoverDto {
    pub fn new(setup: &SsoSetup, accounts: usize, org: Option<&WriteOutcome>) -> Self {
        Self {
            accounts: u32::try_from(accounts).unwrap_or(u32::MAX),
            org_profile_written: org.is_some(),
            backup_path: org
                .and_then(|o| o.backup.as_deref())
                .map(spice_core::redact::redact_name),
            start_url_warning: url_warning(setup),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConfigRowDto {
    pub name: String,
    pub account_id: String,
    pub account_name: String,
    pub account_status: String,
    /// `New`, `Update`, `Unchanged`, `Conflict` or `Skipped`.
    pub status: String,
    /// Keys `aws configure set` writes for this row.
    pub keys: Vec<String>,
    pub note: Option<String>,
}

impl From<&PlannedProfile> for ConfigRowDto {
    fn from(r: &PlannedProfile) -> Self {
        let status = match r.status {
            RowStatus::New => "New",
            RowStatus::Update => "Update",
            RowStatus::Unchanged => "Unchanged",
            RowStatus::Conflict => "Conflict",
            RowStatus::Skipped => "Skipped",
        };
        Self {
            name: spice_core::redact::redact_name(&r.name),
            account_id: r.account_id.clone(),
            account_name: spice_core::redact::redact_name(&r.account_name),
            account_status: spice_core::redact::redact_name(&r.account_status),
            status: status.to_owned(),
            keys: r.keys.iter().map(|k| (*k).to_owned()).collect(),
            note: r.note.map(str::to_owned),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConfigPreviewDto {
    /// The AWS CLI config file that will be written.
    pub path: Option<String>,
    /// The accounts came from the pasted list.
    pub manual: bool,
    pub rows: Vec<ConfigRowDto>,
    pub start_url_warning: Option<String>,
}

impl ConfigPreviewDto {
    pub fn new(setup: &SsoSetup, p: &Preview) -> Self {
        Self {
            path: p.path.as_deref().map(spice_core::redact::redact_name),
            manual: p.manual,
            rows: p.rows.iter().map(ConfigRowDto::from).collect(),
            start_url_warning: url_warning(setup),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ConfigWriteDto {
    pub written: Vec<String>,
    pub backup_path: Option<String>,
}

impl From<&WriteOutcome> for ConfigWriteDto {
    fn from(o: &WriteOutcome) -> Self {
        Self {
            written: o.written.iter().map(|n| redact(n)).collect(),
            backup_path: o.backup.as_deref().map(spice_core::redact::redact_name),
        }
    }
}
