//! auth adapter: credentials and sign-in through the AWS CLI (ADR-0004, docs/11 section 2).
#![forbid(unsafe_code)]

mod cli;
mod export;
mod profiles;

pub use cli::{allowed_env, find_in_path, AwsCliConfig};
pub use export::ExportCredentialsSource;
pub use profiles::{parse_config, parse_profiles, ParsedConfig};
