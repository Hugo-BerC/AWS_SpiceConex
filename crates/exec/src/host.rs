//! `ExecHost`: the real `ProcessHost`. Starts the plugin in a PTY (shell sessions) or with piped
//! stdio (tunnels), keeps a handle for write, resize, kill and exit watching, and delivers output
//! through a bounded channel.
//!
//! Backpressure: output travels over `sync_channel(EVENT_CAPACITY)`. When the consumer is slow the
//! reader thread blocks on `send`, the OS pipe fills, and the remote shell slows down instead of
//! the app growing in memory (docs/10 section 5). Bytes waiting in the channel are counted, and
//! `buffer_limit_bytes` is the bound that count never exceeds.
use crate::plugin::{self, PluginCommand};
use crate::plugin_output::{redacted_excerpt, MAX_EXCERPT_CHARS};
use core::error::{AppError, ErrorKind};
use core::ports::{LaunchMode, PluginLaunch, ProcessEvent, ProcessHandle, ProcessHost};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child as StdChild, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
/// Terminal bytes per chunk.
const CHUNK: usize = 4096;
/// Longest piped line delivered in one event. Longer lines arrive in pieces.
const LINE_MAX: usize = 8192;
/// Events the channel holds before the reader blocks.
pub const EVENT_CAPACITY: usize = 64;
/// How long the exit watcher waits for the readers to drain before it reports the exit.
const DRAIN_GRACE: Duration = Duration::from_millis(300);
const WATCH_INTERVAL: Duration = Duration::from_millis(20);
/// Upper bound of bytes in flight: a full channel plus one event held by each of two readers.
#[must_use]
pub const fn buffer_limit_bytes() -> usize {
    (EVENT_CAPACITY + 2) * LINE_MAX
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
fn io_err(what: &str, e: &dyn std::fmt::Display) -> AppError {
    AppError::new(ErrorKind::Internal, what, &e.to_string(), true)
}
enum ChildKind {
    Pty(Box<dyn portable_pty::Child + Send + Sync>),
    Std(StdChild),
}
impl ChildKind {
    /// `Some(code)` once the process has ended.
    fn try_exit(&mut self) -> Option<Option<i32>> {
        match self {
            Self::Pty(c) => match c.try_wait() {
                Ok(Some(s)) => Some(i32::try_from(s.exit_code()).ok()),
                Ok(None) => None,
                Err(_) => Some(None),
            },
            Self::Std(c) => match c.try_wait() {
                Ok(Some(s)) => Some(s.code()),
                Ok(None) => None,
                Err(_) => Some(None),
            },
        }
    }
    fn kill(&mut self) -> std::io::Result<()> {
        match self {
            Self::Pty(c) => c.kill(),
            Self::Std(c) => c.kill(),
        }
    }
}
#[derive(Default)]
struct Shared {
    child: Mutex<Option<ChildKind>>,
    exit: Mutex<Option<Option<i32>>>,
    stop: AtomicBool,
    readers_active: AtomicUsize,
    in_flight: AtomicUsize,
    high_water: AtomicUsize,
}
fn weight(event: &ProcessEvent) -> usize {
    match event {
        ProcessEvent::Terminal(b) => b.len(),
        ProcessEvent::StdoutLine(s) | ProcessEvent::StderrLine(s) => s.len(),
        ProcessEvent::Exited(_) => 0,
    }
}
/// Blocking send that keeps the in-flight counters. `false` when the consumer is gone.
fn push(shared: &Shared, tx: &SyncSender<ProcessEvent>, event: ProcessEvent) -> bool {
    let w = weight(&event);
    let now = shared.in_flight.fetch_add(w, Ordering::SeqCst) + w;
    shared.high_water.fetch_max(now, Ordering::SeqCst);
    if tx.send(event).is_err() {
        shared.in_flight.fetch_sub(w, Ordering::SeqCst);
        return false;
    }
    true
}
enum Io {
    Pty {
        master: Mutex<Box<dyn MasterPty + Send>>,
        writer: Mutex<Box<dyn Write + Send>>,
    },
    Piped {
        stdin: Mutex<Option<ChildStdin>>,
    },
}
/// A running plugin.
pub struct ExecHandle {
    shared: Arc<Shared>,
    rx: Mutex<Receiver<ProcessEvent>>,
    io: Io,
}
impl ExecHandle {
    /// Highest number of output bytes that were waiting in the buffer at once.
    #[must_use]
    pub fn buffer_high_water(&self) -> usize {
        self.shared.high_water.load(Ordering::SeqCst)
    }
}
impl ProcessHandle for ExecHandle {
    fn write(&self, data: &[u8]) -> Result<(), AppError> {
        match &self.io {
            Io::Pty { writer, .. } => {
                let mut w = lock(writer);
                w.write_all(data)
                    .and_then(|()| w.flush())
                    .map_err(|e| io_err("Terminal write failed", &e))
            }
            Io::Piped { stdin } => match lock(stdin).as_mut() {
                Some(s) => s
                    .write_all(data)
                    .and_then(|()| s.flush())
                    .map_err(|e| io_err("Process write failed", &e)),
                None => Err(AppError::unsupported("The process has no input")),
            },
        }
    }
    fn resize(&self, rows: u16, cols: u16) -> Result<(), AppError> {
        if rows == 0 || cols == 0 {
            return Err(AppError::validation("Invalid terminal size"));
        }
        match &self.io {
            Io::Pty { master, .. } => lock(master)
                .resize(pty_size(rows, cols))
                .map_err(|e| io_err("Terminal resize failed", &e)),
            Io::Piped { .. } => Err(AppError::unsupported("Resize needs a terminal session")),
        }
    }
    fn kill(&self) -> Result<(), AppError> {
        if lock(&self.shared.exit).is_some() {
            return Ok(());
        }
        match lock(&self.shared.child).as_mut() {
            Some(c) => c.kill().map_err(|e| io_err("Kill failed", &e)),
            None => Ok(()),
        }
    }
    fn try_exit(&self) -> Option<Option<i32>> {
        *lock(&self.shared.exit)
    }
    fn poll_event(&self) -> Option<ProcessEvent> {
        let event = lock(&self.rx).try_recv().ok()?;
        self.shared
            .in_flight
            .fetch_sub(weight(&event), Ordering::SeqCst);
        Some(event)
    }
}
impl Drop for ExecHandle {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if lock(&self.shared.exit).is_none() {
            if let Some(c) = lock(&self.shared.child).as_mut() {
                let _ = c.kill();
            }
        }
    }
}
fn pty_size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}
/// Watches the child, then reports the exit after the readers have drained.
fn spawn_watcher(shared: Arc<Shared>, tx: SyncSender<ProcessEvent>) {
    std::thread::spawn(move || {
        let code = loop {
            if shared.stop.load(Ordering::SeqCst) {
                return;
            }
            let status = lock(&shared.child).as_mut().and_then(ChildKind::try_exit);
            if let Some(code) = status {
                break code;
            }
            std::thread::sleep(WATCH_INTERVAL);
        };
        *lock(&shared.exit) = Some(code);
        let deadline = Instant::now() + DRAIN_GRACE;
        while shared.readers_active.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        push(&shared, &tx, ProcessEvent::Exited(code));
    });
}
fn spawn_pty_reader(
    shared: Arc<Shared>,
    tx: SyncSender<ProcessEvent>,
    mut reader: Box<dyn Read + Send>,
) {
    shared.readers_active.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut buf = [0u8; CHUNK];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || !push(&shared, &tx, ProcessEvent::Terminal(buf[..n].to_vec())) {
                break;
            }
        }
        shared.readers_active.fetch_sub(1, Ordering::SeqCst);
    });
}
fn spawn_line_reader<R: Read + Send + 'static>(
    shared: Arc<Shared>,
    tx: SyncSender<ProcessEvent>,
    source: R,
    stderr: bool,
) {
    shared.readers_active.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(source);
        let mut raw = Vec::new();
        loop {
            raw.clear();
            match (&mut reader)
                .take(LINE_MAX as u64)
                .read_until(b'\n', &mut raw)
            {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let text = String::from_utf8_lossy(&raw);
            let line = redacted_excerpt(text.trim_end_matches(['\r', '\n']), MAX_EXCERPT_CHARS);
            let event = if stderr {
                ProcessEvent::StderrLine(line)
            } else {
                ProcessEvent::StdoutLine(line)
            };
            if !push(&shared, &tx, event) {
                break;
            }
        }
        shared.readers_active.fetch_sub(1, Ordering::SeqCst);
    });
}
fn launch_failed(e: &dyn std::fmt::Display) -> AppError {
    AppError::launch_failed(&format!("cannot start the plugin: {e}"))
}
fn spawn_pty(cmd: &PluginCommand, rows: u16, cols: u16) -> Result<ExecHandle, AppError> {
    if rows == 0 || cols == 0 {
        return Err(AppError::validation("Invalid terminal size"));
    }
    let pair = native_pty_system()
        .openpty(pty_size(rows, cols))
        .map_err(|e| launch_failed(&e))?;
    let mut builder = CommandBuilder::new(&cmd.program);
    builder.args(&cmd.args);
    builder.env_clear();
    for (k, v) in cmd.spawn_env() {
        builder.env(k, v.as_str());
    }
    let child = pair
        .slave
        .spawn_command(builder)
        .map_err(|e| launch_failed(&e))?;
    drop(pair.slave);
    let reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| launch_failed(&e))?;
    let writer = pair.master.take_writer().map_err(|e| launch_failed(&e))?;
    let shared = Arc::new(Shared::default());
    *lock(&shared.child) = Some(ChildKind::Pty(child));
    let (tx, rx) = sync_channel(EVENT_CAPACITY);
    spawn_pty_reader(Arc::clone(&shared), tx.clone(), reader);
    spawn_watcher(Arc::clone(&shared), tx);
    Ok(ExecHandle {
        shared,
        rx: Mutex::new(rx),
        io: Io::Pty {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
        },
    })
}
fn spawn_piped(cmd: &PluginCommand) -> Result<ExecHandle, AppError> {
    let mut command = Command::new(&cmd.program);
    command
        .args(&cmd.args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in cmd.spawn_env() {
        command.env(k, v.as_str());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: a tunnel needs no console window.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| launch_failed(&e))?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let shared = Arc::new(Shared::default());
    *lock(&shared.child) = Some(ChildKind::Std(child));
    let (tx, rx) = sync_channel(EVENT_CAPACITY);
    if let Some(out) = stdout {
        spawn_line_reader(Arc::clone(&shared), tx.clone(), out, false);
    }
    if let Some(err) = stderr {
        spawn_line_reader(Arc::clone(&shared), tx.clone(), err, true);
    }
    spawn_watcher(Arc::clone(&shared), tx);
    Ok(ExecHandle {
        shared,
        rx: Mutex::new(rx),
        io: Io::Piped {
            stdin: Mutex::new(stdin),
        },
    })
}
/// The real process host.
#[derive(Debug, Clone, Default)]
pub struct ExecHost {
    plugin_path: Option<PathBuf>,
    extra_env: Vec<(String, String)>,
}
impl ExecHost {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Use this absolute plugin path instead of searching `PATH` (the `settings.toml` override).
    #[must_use]
    pub fn with_plugin_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.plugin_path = Some(path.into());
        self
    }
    /// Extra variables for the child. For tests (stub knobs). Not reachable from the UI.
    #[must_use]
    pub fn with_extra_env(mut self, vars: Vec<(String, String)>) -> Self {
        self.extra_env = vars;
        self
    }
}
impl ProcessHost for ExecHost {
    type Handle = ExecHandle;
    fn spawn(&self, launch: PluginLaunch) -> Result<ExecHandle, AppError> {
        let cwd = std::env::current_dir().ok();
        let program = plugin::resolve_plugin_path(
            self.plugin_path.as_deref(),
            std::env::var_os("PATH"),
            cwd.as_deref(),
        )?;
        let base_env = plugin::filter_env(std::env::vars_os());
        // `launch` owns the response; the command holds the only other copy and is dropped (and
        // wiped) when this function returns.
        let command = plugin::build(&launch, program, base_env, &self.extra_env);
        let mode = launch.mode;
        drop(launch);
        match mode {
            LaunchMode::Pty { rows, cols } => spawn_pty(&command, rows, cols),
            LaunchMode::Piped => spawn_piped(&command),
        }
    }
}
