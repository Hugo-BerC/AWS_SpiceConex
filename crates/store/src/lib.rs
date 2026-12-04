//! store adapter: settings, hash-chained audit and rotating diagnostic log (docs/10 section 8).
//! Paths are injected. Resolving OS directories belongs to `app`.
#![forbid(unsafe_code)]

mod audit;
mod diagnostic;
mod favourites;
mod fsutil;
mod settings;

pub use audit::FileAuditSink;
pub use diagnostic::{sdk_filter, DiagnosticLog, Level};
pub use favourites::{Favourite, FileFavouritesStore};
pub use settings::{FileSettingsStore, LoadedSettings, Settings};
