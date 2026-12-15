//! Create config file (ADR-0019): list the accounts of an AWS Organization (or take a pasted
//! list), preview the profiles to create or update, back up the AWS CLI config file and write
//! the selected profiles through `aws configure set`. Nothing is deleted and profiles outside the
//! selection are not touched. Credentials of the Organizations account come from the AWS CLI
//! after `aws sso login`; no key is typed or stored.
use crate::domain::audit::{AuditAction, ConfigAudit, OpClass, Outcome};
use crate::domain::config_gen::{
    avoid_foreign, backup_stamp, backup_suffix, candidate_names, parse_manual_accounts, plan_row,
    set_commands, ExistingValues, OrgAccount, PlannedProfile, RowStatus, SsoSetup, MAX_ACCOUNTS,
    READ_KEYS,
};
use crate::domain::context::Generation;
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsConfigFile, Clock, CredentialSource, OrgApi, Scope};
use crate::services::audit::{AuditRequest, AuditService};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio_util::sync::CancellationToken;

/// Pages of `ListAccounts` read at most (20 accounts per page is the API maximum).
const MAX_PAGES: usize = 60;

/// User text for an AccessDenied on `ListAccounts`.
pub const LIST_DENIED_TEXT: &str = "The role in the Organizations account cannot list accounts (organizations:ListAccounts). Use the management account or a delegated administrator account, or enter the accounts by hand.";

/// The preview table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The config file the CLI writes.
    pub path: Option<String>,
    pub rows: Vec<PlannedProfile>,
    /// True when the accounts came from the pasted list.
    pub manual: bool,
}

/// What one write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteOutcome {
    pub written: Vec<String>,
    pub backup: Option<String>,
}

/// Result of listing the accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovered {
    pub accounts: usize,
    /// Set when the Organizations account profile had to be created or updated first.
    pub org_profile: Option<WriteOutcome>,
}

struct Source {
    setup: SsoSetup,
    accounts: Vec<OrgAccount>,
    manual: bool,
}

struct Plan {
    setup: SsoSetup,
    rows: Vec<PlannedProfile>,
}

pub struct ConfigSetupService<O, C, W, S, K> {
    org: Arc<O>,
    creds: Arc<C>,
    file: Arc<W>,
    audit: Arc<AuditService<S, K>>,
    clock: Arc<K>,
    source: Mutex<Option<Source>>,
    plan: Mutex<Option<Plan>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn list_error(mut e: AppError) -> AppError {
    if e.kind == ErrorKind::AccessDenied {
        LIST_DENIED_TEXT.clone_into(&mut e.user_message);
    }
    e
}

impl<O, C, W, S, K> ConfigSetupService<O, C, W, S, K>
where
    O: OrgApi,
    C: CredentialSource,
    W: AwsConfigFile,
    S: AuditSink,
    K: Clock,
{
    pub fn new(
        org: Arc<O>,
        creds: Arc<C>,
        file: Arc<W>,
        audit: Arc<AuditService<S, K>>,
        clock: Arc<K>,
    ) -> Self {
        Self {
            org,
            creds,
            file,
            audit,
            clock,
            source: Mutex::new(None),
            plan: Mutex::new(None),
        }
    }

    pub fn path(&self) -> Option<String> {
        self.file.path()
    }

    /// Create or update the Organizations account profile, sign in to it with `aws sso login`,
    /// and list the accounts with `ListAccounts`.
    pub async fn discover(
        &self,
        setup: SsoSetup,
        cancel: &CancellationToken,
    ) -> Result<Discovered, AppError> {
        *lock(&self.plan) = None;
        let name = setup.org_profile().to_owned();
        let me = OrgAccount {
            id: setup.org_account_id().to_owned(),
            name: name.clone(),
            status: "ACTIVE".to_owned(),
        };
        let existing = self.read_existing(std::slice::from_ref(&name)).await?;
        let row = plan_row(&setup, &name, &me, existing[0].as_ref(), true);
        let org_profile = match row.status {
            RowStatus::Conflict => {
                return Err(AppError::validation(&format!(
                    "Profile \"{name}\": {}. Choose another name for the Organizations account profile.",
                    row.note.unwrap_or("conflict")
                )))
            }
            s if s.writable() => Some(self.apply(&setup, &[row]).await?),
            _ => None,
        };
        self.creds.sign_in(&name, cancel).await?;
        let credentials = self.creds.resolve(&name, cancel).await?;
        let scope = Scope {
            profile: &name,
            region: setup.sso_region(),
            generation: Generation(0),
            credentials: &credentials,
        };
        let mut accounts: Vec<OrgAccount> = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            if cancel.is_cancelled() {
                return Err(AppError::cancelled());
            }
            let page = self
                .org
                .list_accounts(&scope, token.as_deref())
                .await
                .map_err(list_error)?;
            accounts.extend(page.accounts);
            token = page.next_token;
            if token.is_none() || accounts.len() >= MAX_ACCOUNTS {
                break;
            }
        }
        drop(credentials);
        accounts.truncate(MAX_ACCOUNTS);
        let n = accounts.len();
        *lock(&self.source) = Some(Source {
            setup,
            accounts,
            manual: false,
        });
        Ok(Discovered {
            accounts: n,
            org_profile,
        })
    }

    /// The manual fallback: accounts from pasted lines. No AWS call.
    pub fn use_manual(&self, setup: SsoSetup, text: &str) -> Result<usize, AppError> {
        let accounts = parse_manual_accounts(text)?;
        let n = accounts.len();
        *lock(&self.plan) = None;
        *lock(&self.source) = Some(Source {
            setup,
            accounts,
            manual: true,
        });
        Ok(n)
    }

    /// Names, diff against the current config and the stored plan the write uses.
    pub async fn preview(
        &self,
        setup: SsoSetup,
        include_inactive: bool,
    ) -> Result<Preview, AppError> {
        let (accounts, manual) = {
            let g = lock(&self.source);
            match g.as_ref() {
                Some(s) if s.setup.same_source(&setup) => (s.accounts.clone(), s.manual),
                _ => {
                    return Err(AppError::validation(
                        "List the accounts first (or again after changing the start URL, SSO region or Organizations account)",
                    ))
                }
            }
        };
        let first = candidate_names(&accounts);
        let existing = self.read_existing(&first).await?;
        let names: Vec<String> = first
            .iter()
            .zip(&accounts)
            .zip(&existing)
            .map(|((n, a), e)| avoid_foreign(n, &a.id, e.as_ref()))
            .collect();
        let moved: Vec<String> = names
            .iter()
            .zip(&first)
            .filter(|(n, f)| n != f)
            .map(|(n, _)| n.clone())
            .collect();
        let moved_existing = self.read_existing(&moved).await?;
        let mut seen = BTreeSet::new();
        let mut rows = Vec::with_capacity(accounts.len());
        for (i, (name, account)) in names.iter().zip(&accounts).enumerate() {
            let have = if name == &first[i] {
                existing[i].as_ref()
            } else {
                moved
                    .iter()
                    .position(|m| m == name)
                    .and_then(|p| moved_existing[p].as_ref())
            };
            let mut row = plan_row(&setup, name, account, have, include_inactive);
            if !seen.insert(name.clone()) {
                row.status = RowStatus::Conflict;
                row.keys.clear();
                row.note = Some("Another account in this list has the same profile name");
            }
            rows.push(row);
        }
        *lock(&self.plan) = Some(Plan {
            setup,
            rows: rows.clone(),
        });
        Ok(Preview {
            path: self.file.path(),
            rows,
            manual,
        })
    }

    /// Back up the config file and write the selected rows of the last preview.
    pub async fn write(&self, names: &[String]) -> Result<WriteOutcome, AppError> {
        let (setup, rows) = {
            let g = lock(&self.plan);
            let Some(plan) = g.as_ref() else {
                return Err(AppError::validation("Preview the profiles first"));
            };
            let wanted: BTreeSet<&str> = names.iter().map(String::as_str).collect();
            if wanted
                .iter()
                .any(|n| !plan.rows.iter().any(|r| r.name == *n))
            {
                return Err(AppError::validation(
                    "A selected profile is not in the preview",
                ));
            }
            let rows: Vec<PlannedProfile> = plan
                .rows
                .iter()
                .filter(|r| wanted.contains(r.name.as_str()) && r.status.writable())
                .cloned()
                .collect();
            (plan.setup.clone(), rows)
        };
        if rows.is_empty() {
            return Err(AppError::validation(
                "Select at least one new or changed profile",
            ));
        }
        let out = self.apply(&setup, &rows).await;
        // The file changed (or may have): a new preview is needed before another write.
        *lock(&self.plan) = None;
        out
    }

    /// Values of `READ_KEYS` for each name that is a profile today; `None` for the others.
    async fn read_existing(
        &self,
        names: &[String],
    ) -> Result<Vec<Option<ExistingValues>>, AppError> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let known: BTreeSet<String> = self
            .creds
            .list_profiles()
            .await?
            .into_iter()
            .map(|p| p.name)
            .collect();
        let present: Vec<String> = names
            .iter()
            .filter(|n| known.contains(*n))
            .cloned()
            .collect();
        let values = if present.is_empty() {
            Vec::new()
        } else {
            self.file.read(&present, &READ_KEYS).await?
        };
        Ok(names
            .iter()
            .map(|n| {
                present
                    .iter()
                    .position(|p| p == n)
                    .and_then(|i| values.get(i).cloned())
            })
            .collect())
    }

    /// Backup, audit intent (fail closed), the `configure set` calls, audit outcome.
    async fn apply(
        &self,
        setup: &SsoSetup,
        rows: &[PlannedProfile],
    ) -> Result<WriteOutcome, AppError> {
        let stamp = backup_stamp(self.clock.now());
        let backup = self.file.backup(&backup_suffix(&stamp)).await?;
        let names: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
        let mut req = AuditRequest::new(AuditAction::ConfigWritten, OpClass::Local);
        req.targets.clone_from(&names);
        req.config = Some(ConfigAudit {
            profile_count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
            backup_path: backup.clone(),
            sso_host: setup.start_url().host().to_owned(),
        });
        self.audit.record_intent(req.clone()).await?;
        for (done, row) in rows.iter().enumerate() {
            for (key, value) in set_commands(setup, row) {
                if let Err(e) = self.file.set(&row.name, key, &value).await {
                    let _ = self
                        .audit
                        .record_outcome(req, Outcome::Failure, Some(e.kind))
                        .await;
                    let restore = backup.as_deref().map_or_else(
                        || " No backup was needed (there was no config file).".to_owned(),
                        |b| format!(" The previous file is saved as {b}."),
                    );
                    return Err(AppError::new(
                        e.kind,
                        &format!(
                            "Writing profile \"{}\" failed after {done} of {} profiles.{restore}",
                            row.name,
                            rows.len()
                        ),
                        &e.detail_redacted,
                        true,
                    ));
                }
            }
        }
        let _ = self.audit.record_outcome(req, Outcome::Success, None).await;
        Ok(WriteOutcome {
            written: names,
            backup,
        })
    }
}
