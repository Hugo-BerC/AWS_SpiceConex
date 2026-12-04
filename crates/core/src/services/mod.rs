//! Application services, generic over the ports (no `dyn`).
pub mod audit;
pub mod context;
pub mod fleet;

#[cfg(all(test, feature = "fakes"))]
mod tests;
