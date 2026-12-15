//! auth adapter: credentials and sign-in through the AWS CLI (ADR-0004, docs/11 section 2), and
//! the AWS CLI config file writes of Create config file (ADR-0019).
#![forbid(unsafe_code)]

mod cli;
mod config_file;
mod export;
mod profiles;

pub use cli::{allowed_env, find_in_path, AwsCliConfig};
pub use config_file::CliConfigFile;
pub use export::ExportCredentialsSource;
pub use profiles::{parse_config, parse_profiles, ParsedConfig};
