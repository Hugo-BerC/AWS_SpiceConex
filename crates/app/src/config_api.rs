//! Command logic of Create config file (ADR-0019), validated at the trust boundary. Kept apart
//! from `Api` because it has its own ports (Organizations and the config file writer).
use crate::api::ApiResult;
use crate::config_dto::{ConfigDiscoverDto, ConfigPreviewDto, ConfigSetupInput, ConfigWriteDto};
use crate::dto::AppErrorDto;
use spice_core::domain::config_gen::{validate_profile_name, MAX_ACCOUNTS};
use spice_core::error::AppError;
use spice_core::ports::{AuditSink, AwsConfigFile, Clock, CredentialSource, OrgApi};
use spice_core::services::config_setup::ConfigSetupService;
use std::sync::{Mutex, MutexGuard};
use tokio_util::sync::CancellationToken;

/// Largest pasted account list accepted.
pub const MAX_MANUAL_BYTES: usize = 100 * 1024;
const MAX_FIELD: usize = 512;

pub struct ConfigApi<O, C, W, S, K> {
    svc: ConfigSetupService<O, C, W, S, K>,
    cancel: Mutex<Option<CancellationToken>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn bad(text: &str) -> AppErrorDto {
    AppError::validation(text).into()
}

fn check_input(input: &ConfigSetupInput) -> ApiResult<()> {
    let fields = [
        &input.start_url,
        &input.sso_region,
        &input.region,
        &input.role_name,
        &input.org_account_id,
        &input.org_profile,
    ];
    if fields.iter().any(|f| f.len() > MAX_FIELD) {
        return Err(bad("A field is too long"));
    }
    Ok(())
}

impl<O, C, W, S, K> ConfigApi<O, C, W, S, K>
where
    O: OrgApi,
    C: CredentialSource,
    W: AwsConfigFile,
    S: AuditSink,
    K: Clock,
{
    pub fn new(svc: ConfigSetupService<O, C, W, S, K>) -> Self {
        Self {
            svc,
            cancel: Mutex::new(None),
        }
    }

    /// `manual_accounts` set: use the pasted list (no AWS call, no sign-in). Otherwise create
    /// the Organizations account profile if needed, sign in with `aws sso login` and list the
    /// accounts.
    pub async fn discover(
        &self,
        input: &ConfigSetupInput,
        manual_accounts: Option<&str>,
    ) -> ApiResult<ConfigDiscoverDto> {
        check_input(input)?;
        let setup = input.setup()?;
        if let Some(text) = manual_accounts {
            if text.len() > MAX_MANUAL_BYTES {
                return Err(bad("The account list is too long"));
            }
            let n = self.svc.use_manual(setup.clone(), text)?;
            return Ok(ConfigDiscoverDto::new(&setup, n, None));
        }
        let token = CancellationToken::new();
        {
            let mut slot = lock(&self.cancel);
            if slot.is_some() {
                return Err(bad("Accounts are already being listed"));
            }
            *slot = Some(token.clone());
        }
        let result = self.svc.discover(setup.clone(), &token).await;
        *lock(&self.cancel) = None;
        let d = result?;
        Ok(ConfigDiscoverDto::new(
            &setup,
            d.accounts,
            d.org_profile.as_ref(),
        ))
    }

    pub async fn preview(
        &self,
        input: &ConfigSetupInput,
        include_inactive: bool,
    ) -> ApiResult<ConfigPreviewDto> {
        check_input(input)?;
        let setup = input.setup()?;
        let p = self.svc.preview(setup.clone(), include_inactive).await?;
        Ok(ConfigPreviewDto::new(&setup, &p))
    }

    pub async fn write(&self, names: &[String]) -> ApiResult<ConfigWriteDto> {
        if names.is_empty() || names.len() > MAX_ACCOUNTS {
            return Err(bad("Select between 1 and 1000 profiles"));
        }
        for n in names {
            validate_profile_name(n)?;
        }
        let out = self.svc.write(names).await?;
        Ok(ConfigWriteDto::from(&out))
    }

    /// Cancel a running sign-in or listing. True when one was running.
    pub fn cancel(&self) -> bool {
        match lock(&self.cancel).as_ref() {
            Some(t) => {
                t.cancel();
                true
            }
            None => false,
        }
    }
}
