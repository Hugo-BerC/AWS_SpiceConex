//! PTY host over `portable-pty` (spike S1).
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::fmt;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct PtyError(pub String);

impl fmt::Display for PtyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pty error: {}", self.0)
    }
}

impl std::error::Error for PtyError {}

fn map<E: fmt::Display>(e: E) -> PtyError {
    PtyError(e.to_string())
}

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

pub struct PtySession {
    child: Box<dyn Child + Send + Sync>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    rx: Receiver<Vec<u8>>,
}

/// Spawn `program` in a PTY with a cleared environment plus `vars`.
///
/// # Errors
/// Returns `PtyError` when the PTY cannot be opened or the program cannot start.
pub fn spawn_in_pty(
    program: &Path,
    args: &[String],
    vars: &[(String, String)],
    rows: u16,
    cols: u16,
) -> Result<PtySession, PtyError> {
    let pair = native_pty_system().openpty(size(rows, cols)).map_err(map)?;
    let mut cmd = CommandBuilder::new(program);
    cmd.args(args);
    cmd.env_clear();
    for (k, v) in vars {
        cmd.env(k, v);
    }
    let child = pair.slave.spawn_command(cmd).map_err(map)?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(map)?;
    let writer = pair.master.take_writer().map_err(map)?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    Ok(PtySession {
        child,
        master: pair.master,
        writer,
        rx,
    })
}

impl PtySession {
    /// # Errors
    /// Returns `PtyError` when the write fails.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), PtyError> {
        self.writer.write_all(bytes).map_err(map)?;
        self.writer.flush().map_err(map)
    }

    /// # Errors
    /// Returns `PtyError` when the resize fails.
    pub fn resize(&self, rows: u16, cols: u16) -> Result<(), PtyError> {
        self.master.resize(size(rows, cols)).map_err(map)
    }

    /// Collect output until `needle` appears or `timeout` passes. Returns all output so far.\n    /// Answers the cursor-position query (`ESC [ 6 n`) that ConPTY emits, as a terminal would.
    #[must_use]
    pub fn read_until(&mut self, needle: &str, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        let mut acc = Vec::new();
        loop {
            if String::from_utf8_lossy(&acc).contains(needle) {
                break;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match self.rx.recv_timeout(left) {
                Ok(chunk) => {
                    // ConPTY asks the host for the cursor position and stalls until answered.
                    if chunk.windows(4).any(|w| w == b"\x1b[6n") {
                        let _ = self.write(b"\x1b[1;1R");
                    }
                    acc.extend_from_slice(&chunk);
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        String::from_utf8_lossy(&acc).into_owned()
    }

    /// Collect output until the reader closes or `timeout` passes.
    #[must_use]
    pub fn read_to_end(&mut self, timeout: Duration) -> String {
        self.read_until("\u{0}never", timeout)
    }

    /// Wait for the child to exit. Returns the exit code, or `None` on timeout.
    #[must_use]
    pub fn wait_exit(&mut self, timeout: Duration) -> Option<u32> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status.exit_code());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        None
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.kill();
    }
}
