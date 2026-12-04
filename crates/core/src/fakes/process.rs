use super::lock;
use crate::error::AppError;
use crate::ports::{LaunchMode, PluginLaunch, ProcessEvent, ProcessHandle, ProcessHost};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// What a spawn asked for, for assertions. The fake mirrors the real adapter's split: the
/// response travels in `env`, never in `argv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedLaunch {
    pub mode: LaunchMode,
    /// Command-line arguments. Never contains the response.
    pub argv: Vec<String>,
    /// Environment variables as (name, value). Holds the response.
    pub env: Vec<(String, String)>,
}

/// Name of the variable that carries the `StartSession` response (docs/09 section 3).
pub const RESPONSE_ENV: &str = "AWS_SSM_START_SESSION_RESPONSE";

#[derive(Default)]
struct HandleState {
    events: Mutex<VecDeque<ProcessEvent>>,
    written: Mutex<Vec<u8>>,
    size: Mutex<Option<(u16, u16)>>,
    exit: Mutex<Option<Option<i32>>>,
    kill_calls: AtomicUsize,
    ignore_kill: bool,
}

impl HandleState {
    fn finish(&self, code: Option<i32>) {
        let mut exit = lock(&self.exit);
        if exit.is_none() {
            *exit = Some(code);
            lock(&self.events).push_back(ProcessEvent::Exited(code));
        }
    }
}

#[derive(Default)]
struct Inner {
    spawn_error: Option<AppError>,
    scripted: Vec<ProcessEvent>,
    ignore_kill: bool,
    launches: Vec<RecordedLaunch>,
    handles: Vec<Arc<HandleState>>,
}

/// Fake process host. Cloning shares state, so a test keeps a clone to steer spawned handles.
#[derive(Clone, Default)]
pub struct FakeProcess {
    inner: Arc<Mutex<Inner>>,
}

impl FakeProcess {
    pub fn new() -> Self {
        Self::default()
    }
    /// Make the next spawns fail; `None` clears it.
    pub fn set_spawn_error(&self, err: Option<AppError>) {
        lock(&self.inner).spawn_error = err;
    }
    /// Events delivered to every handle right after spawn.
    pub fn script(&self, events: Vec<ProcessEvent>) {
        lock(&self.inner).scripted = events;
    }
    /// When true, handles started later ignore `kill` (a hung plugin).
    pub fn set_ignore_kill_request(&self, ignore: bool) {
        lock(&self.inner).ignore_kill = ignore;
    }
    pub fn launches(&self) -> Vec<RecordedLaunch> {
        lock(&self.inner).launches.clone()
    }
    pub fn spawn_count(&self) -> usize {
        lock(&self.inner).launches.len()
    }
    /// Control surface of the n-th spawned handle.
    pub fn control(&self, index: usize) -> Option<FakeHandleControl> {
        lock(&self.inner)
            .handles
            .get(index)
            .map(|s| FakeHandleControl(Arc::clone(s)))
    }
}

/// Test-side view of one spawned handle.
pub struct FakeHandleControl(Arc<HandleState>);

impl FakeHandleControl {
    pub fn push_event(&self, event: ProcessEvent) {
        lock(&self.0.events).push_back(event);
    }
    /// The process exits on its own.
    pub fn exit(&self, code: Option<i32>) {
        self.0.finish(code);
    }
    pub fn kill_calls(&self) -> usize {
        self.0.kill_calls.load(Ordering::SeqCst)
    }
    pub fn written(&self) -> Vec<u8> {
        lock(&self.0.written).clone()
    }
    pub fn size(&self) -> Option<(u16, u16)> {
        *lock(&self.0.size)
    }
}

/// Handle returned by `FakeProcess::spawn`.
pub struct FakeHandle(Arc<HandleState>);

impl ProcessHandle for FakeHandle {
    fn write(&self, data: &[u8]) -> Result<(), AppError> {
        lock(&self.0.written).extend_from_slice(data);
        Ok(())
    }
    fn resize(&self, rows: u16, cols: u16) -> Result<(), AppError> {
        *lock(&self.0.size) = Some((rows, cols));
        Ok(())
    }
    fn kill(&self) -> Result<(), AppError> {
        self.0.kill_calls.fetch_add(1, Ordering::SeqCst);
        if !self.0.ignore_kill {
            self.0.finish(None);
        }
        Ok(())
    }
    fn try_exit(&self) -> Option<Option<i32>> {
        *lock(&self.0.exit)
    }
    fn poll_event(&self) -> Option<ProcessEvent> {
        lock(&self.0.events).pop_front()
    }
}

impl ProcessHost for FakeProcess {
    type Handle = FakeHandle;

    fn spawn(&self, launch: PluginLaunch) -> Result<FakeHandle, AppError> {
        let mut inner = lock(&self.inner);
        if let Some(e) = inner.spawn_error.clone() {
            return Err(e);
        }
        inner.launches.push(RecordedLaunch {
            mode: launch.mode,
            argv: vec![
                launch.region.clone(),
                "StartSession".to_owned(),
                launch.profile.clone(),
                launch.request_json.clone(),
            ],
            env: vec![(RESPONSE_ENV.to_owned(), launch.response.expose().clone())],
        });
        let events: VecDeque<ProcessEvent> = inner.scripted.iter().cloned().collect();
        let exit = inner.scripted.iter().find_map(|e| match e {
            ProcessEvent::Exited(code) => Some(*code),
            _ => None,
        });
        let state = Arc::new(HandleState {
            events: Mutex::new(events),
            exit: Mutex::new(exit),
            ignore_kill: inner.ignore_kill,
            ..HandleState::default()
        });
        inner.handles.push(Arc::clone(&state));
        Ok(FakeHandle(state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;

    fn launch(token: &str) -> PluginLaunch {
        PluginLaunch {
            mode: LaunchMode::Piped,
            response: Secret::new(format!(r#"{{"TokenValue":"{token}"}}"#)),
            region: "us-east-1".to_owned(),
            profile: "dev".to_owned(),
            request_json: "{}".to_owned(),
        }
    }

    #[test]
    fn records_token_in_env_not_argv() {
        let p = FakeProcess::new();
        assert!(p.spawn(launch("tok-1")).is_ok());
        let l = p.launches();
        assert_eq!(l.len(), 1);
        assert!(l[0]
            .env
            .iter()
            .any(|(k, v)| k == RESPONSE_ENV && v.contains("tok-1")));
        assert!(l[0].argv.iter().all(|a| !a.contains("tok-1")));
    }

    #[test]
    fn spawn_failure_is_scripted() {
        let p = FakeProcess::new();
        p.set_spawn_error(Some(AppError::launch_failed("boom")));
        assert!(p.spawn(launch("t")).is_err());
        assert_eq!(p.spawn_count(), 0);
    }

    #[test]
    fn scripted_events_then_exit_on_demand() {
        let p = FakeProcess::new();
        p.script(vec![ProcessEvent::StdoutLine("hello".to_owned())]);
        let h = p
            .spawn(launch("t"))
            .unwrap_or_else(|_| unreachable!("spawn ok"));
        assert_eq!(
            h.poll_event(),
            Some(ProcessEvent::StdoutLine("hello".to_owned()))
        );
        assert_eq!(h.poll_event(), None);
        assert_eq!(h.try_exit(), None);
        if let Some(c) = p.control(0) {
            c.exit(Some(3));
        }
        assert_eq!(h.try_exit(), Some(Some(3)));
        assert_eq!(h.poll_event(), Some(ProcessEvent::Exited(Some(3))));
    }

    #[test]
    fn kill_ends_process_unless_ignored() {
        let p = FakeProcess::new();
        let h = p
            .spawn(launch("t"))
            .unwrap_or_else(|_| unreachable!("spawn ok"));
        assert!(h.kill().is_ok());
        assert!(h.try_exit().is_some());

        p.set_ignore_kill_request(true);
        let h2 = p
            .spawn(launch("t"))
            .unwrap_or_else(|_| unreachable!("spawn ok"));
        assert!(h2.kill().is_ok());
        assert!(h2.try_exit().is_none());
        assert_eq!(p.control(1).map(|c| c.kill_calls()), Some(1));
    }

    #[test]
    fn write_and_resize_are_recorded() {
        let p = FakeProcess::new();
        let h = p
            .spawn(launch("t"))
            .unwrap_or_else(|_| unreachable!("spawn ok"));
        assert!(h.write(b"ls\n").is_ok());
        assert!(h.resize(24, 80).is_ok());
        let c = p.control(0);
        assert_eq!(
            c.as_ref().map(FakeHandleControl::written),
            Some(b"ls\n".to_vec())
        );
        assert_eq!(c.and_then(|c| c.size()), Some((24, 80)));
    }
}
