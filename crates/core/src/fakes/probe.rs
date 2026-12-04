use super::lock;
use crate::error::AppError;
use crate::ports::PortProbe;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

/// First port the fake hands out for Auto.
const AUTO_BASE: u16 = 40_000;

/// Fake local-port checks: a set of busy ports and a scripted connect result.
pub struct FakePortProbe {
    busy: Mutex<BTreeSet<u16>>,
    connect_ok: AtomicBool,
    is_free_calls: AtomicUsize,
    connect_calls: AtomicUsize,
}

impl Default for FakePortProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl FakePortProbe {
    pub fn new() -> Self {
        Self {
            busy: Mutex::new(BTreeSet::new()),
            connect_ok: AtomicBool::new(true),
            is_free_calls: AtomicUsize::new(0),
            connect_calls: AtomicUsize::new(0),
        }
    }
    pub fn set_busy(&self, port: u16) {
        lock(&self.busy).insert(port);
    }
    pub fn set_free(&self, port: u16) {
        lock(&self.busy).remove(&port);
    }
    pub fn set_connect_result(&self, ok: bool) {
        self.connect_ok.store(ok, Ordering::SeqCst);
    }
    pub fn is_free_calls(&self) -> usize {
        self.is_free_calls.load(Ordering::SeqCst)
    }
    pub fn connect_calls(&self) -> usize {
        self.connect_calls.load(Ordering::SeqCst)
    }
}

impl PortProbe for FakePortProbe {
    fn is_free(&self, port: u16) -> bool {
        self.is_free_calls.fetch_add(1, Ordering::SeqCst);
        !lock(&self.busy).contains(&port)
    }
    fn connect(&self, _port: u16) -> bool {
        self.connect_calls.fetch_add(1, Ordering::SeqCst);
        self.connect_ok.load(Ordering::SeqCst)
    }
    fn pick_free(&self) -> Result<u16, AppError> {
        let busy = lock(&self.busy);
        (AUTO_BASE..=u16::MAX)
            .find(|p| !busy.contains(p))
            .ok_or_else(|| AppError::port_busy(AUTO_BASE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_ports_and_auto_pick() {
        let p = FakePortProbe::new();
        assert!(p.is_free(8080));
        p.set_busy(8080);
        assert!(!p.is_free(8080));
        p.set_free(8080);
        assert!(p.is_free(8080));
        p.set_busy(AUTO_BASE);
        assert_eq!(p.pick_free().ok(), Some(AUTO_BASE + 1));
        assert_eq!(p.is_free_calls(), 3);
    }

    #[test]
    fn connect_is_scripted() {
        let p = FakePortProbe::new();
        assert!(p.connect(1));
        p.set_connect_result(false);
        assert!(!p.connect(1));
        assert_eq!(p.connect_calls(), 2);
    }
}
