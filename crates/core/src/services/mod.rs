//! Application services, generic over the ports (no `dyn`).
pub mod audit;
pub mod context;
pub mod fleet;
pub mod preflight;
pub mod runs;
pub mod session;
pub mod tunnel;

#[cfg(all(test, feature = "fakes"))]
mod run_tests;
#[cfg(all(test, feature = "fakes"))]
mod tests;
