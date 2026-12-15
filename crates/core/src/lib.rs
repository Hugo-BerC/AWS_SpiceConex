//! Domain and ports (docs/10-architecture.md sections 2 and 5).
#![forbid(unsafe_code)]

pub mod applog;
pub mod domain;
pub mod error;
pub mod ports;
pub mod redact;
pub mod secret;
pub mod services;

#[cfg(feature = "fakes")]
pub mod fakes;
