//! Domain and ports (docs/10-architecture.md sections 2 and 5).
#![forbid(unsafe_code)]

pub mod domain;
pub mod error;
pub mod ports;
pub mod redact;
pub mod secret;

#[cfg(feature = "fakes")]
pub mod fakes;
