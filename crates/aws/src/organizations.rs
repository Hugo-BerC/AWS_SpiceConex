//! AWS Organizations `ListAccounts` for Create config file (ADR-0019). Read-only, standard
//! retry. The endpoint is the global one the SDK resolves for the partition.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_smithy_types::error::metadata::ProvideErrorMetadata;
use core::domain::config_gen::OrgAccount;
use core::error::{AppError, ErrorKind};
use core::ports::{OrgAccountsPage, OrgApi, Scope};

/// IAM actions of Create config file, for documentation only.
pub const ORGANIZATIONS_ACTIONS: &[&str] = &["organizations:ListAccounts"];

/// The API maximum page size of `ListAccounts`.
const PAGE_SIZE: i32 = 20;

impl OrgApi for SdkAws {
    async fn list_accounts(
        &self,
        s: &Scope<'_>,
        next_token: Option<&str>,
    ) -> Result<OrgAccountsPage, AppError> {
        let client = aws_sdk_organizations::Client::new(&self.sdk_config(s));
        let mut req = client.list_accounts().max_results(PAGE_SIZE);
        if let Some(t) = next_token {
            req = req.next_token(t);
        }
        let out = req.send().await.map_err(|e| {
            if ProvideErrorMetadata::code(&e) == Some("AWSOrganizationsNotInUseException") {
                let detail = aws_smithy_types::error::display::DisplayErrorContext(&e).to_string();
                AppError::new(
                    ErrorKind::NotFound,
                    "This account is not in an AWS Organization. Enter the accounts by hand.",
                    &detail,
                    true,
                )
            } else {
                map_sdk_error("organizations:ListAccounts", &e)
            }
        })?;
        let accounts = out
            .accounts()
            .iter()
            .filter_map(|a| {
                let id = a.id()?.to_owned();
                // `State` replaces the older `Status`; read whichever is present.
                let status = a
                    .state()
                    .map(|s| s.as_str().to_owned())
                    .or_else(|| a.status().map(|s| s.as_str().to_owned()))
                    .unwrap_or_default();
                Some(OrgAccount {
                    name: a.name().unwrap_or(&id).to_owned(),
                    id,
                    status,
                })
            })
            .collect();
        Ok(OrgAccountsPage {
            accounts,
            next_token: out.next_token().map(str::to_owned),
        })
    }
}
