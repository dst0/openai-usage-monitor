use super::managed_app_server_daemon_state::ManagedAppServerDaemonState;
use std::{
    fs::{self, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

/// The pid record the Codex CLI writes for its managed app-server daemon is a
/// few hundred bytes; anything larger is not that record.
const MAX_DAEMON_PID_RECORD_BYTES: u64 = 16 * 1024;

/// Reads `<codex home>/app-server-daemon/daemon.pid`, which `codex
/// app-server daemon start` writes for the long-lived daemon it runs from
/// `<codex home>/packages/app-server-daemon/` (`codex app-server --listen
/// unix:// --managed-daemon`), and checks the recorded process against the
/// kernel's start time, so a recycled PID is never taken for the daemon. The
/// record's `processIdentity.startSeconds`/`startMicroseconds` are the
/// kernel's `pbi_start_tvsec`/`pbi_start_tvusec` (checked live on
/// 2026-12-13 against Codex CLI 0.171.0-alpha.13).
pub(crate) struct ManagedAppServerDaemonProbe<F> {
    record: PathBuf,
    process_start: F,
}

impl<F: Fn(u32) -> Result<Option<(u64, u32)>, String>> ManagedAppServerDaemonProbe<F> {
    /// `process_start` returns a live process's start time as seconds and
    /// microseconds, `Ok(None)` when no process has that PID, or an error
    /// when it cannot tell.
    pub(crate) fn new(home: &Path, process_start: F) -> Self {
        Self {
            record: home.join("app-server-daemon").join("daemon.pid"),
            process_start,
        }
    }

    pub(crate) fn state(&self) -> ManagedAppServerDaemonState {
        let bytes = match self.read_record() {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return ManagedAppServerDaemonState::NotRunning,
            Err(error) => return ManagedAppServerDaemonState::Unknown(error),
        };
        let Some((pid, seconds, microseconds)) = parse_record(&bytes) else {
            return ManagedAppServerDaemonState::Unknown(
                "app-server daemon pid record has no process identity".into(),
            );
        };
        match (self.process_start)(pid) {
            Ok(Some(start)) if start == (seconds, microseconds) => {
                ManagedAppServerDaemonState::Running {
                    pid,
                    started_at_secs: seconds,
                }
            }
            Ok(_) => ManagedAppServerDaemonState::NotRunning,
            Err(error) => ManagedAppServerDaemonState::Unknown(error),
        }
    }

    fn read_record(&self) -> Result<Option<Vec<u8>>, String> {
        let named = match fs::symlink_metadata(&self.record) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("app-server daemon pid record: {error}")),
        };
        // SAFETY: geteuid has no preconditions and cannot mutate memory.
        let uid = unsafe { libc::geteuid() };
        if !named.is_file() || named.uid() != uid || named.len() > MAX_DAEMON_PID_RECORD_BYTES {
            return Err("app-server daemon pid record is unsafe or too large".into());
        }
        // O_NONBLOCK: a record swapped for a FIFO after the check above must
        // not block the switch before the inode comparison below.
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.record)
            .map_err(|error| format!("app-server daemon pid record: {error}"))?;
        let opened = file
            .metadata()
            .map_err(|error| format!("app-server daemon pid record: {error}"))?;
        if opened.dev() != named.dev() || opened.ino() != named.ino() {
            return Err("app-server daemon pid record changed while opening".into());
        }
        let mut bytes = Vec::new();
        file.by_ref()
            .take(MAX_DAEMON_PID_RECORD_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("app-server daemon pid record: {error}"))?;
        if bytes.len() as u64 > MAX_DAEMON_PID_RECORD_BYTES {
            return Err("app-server daemon pid record is unsafe or too large".into());
        }
        Ok(Some(bytes))
    }
}

/// The PID and macOS start time (`processIdentity.startSeconds` and
/// `startMicroseconds`) of a pid record.
fn parse_record(bytes: &[u8]) -> Option<(u32, u64, u32)> {
    let record: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let pid = u32::try_from(record["pid"].as_u64()?)
        .ok()
        .filter(|pid| *pid > 1)?;
    let identity = &record["processIdentity"];
    let seconds = identity["startSeconds"].as_u64()?;
    let microseconds = u32::try_from(identity["startMicroseconds"].as_u64()?).ok()?;
    Some((pid, seconds, microseconds))
}

/// Splits the kernel birth token `seconds:micros` that
/// `ProcessIdentity::from_kernel` gives on macOS.
pub(crate) fn parse_birth(token: &str) -> Option<(u64, u32)> {
    let (seconds, microseconds) = token.split_once(':')?;
    Some((seconds.parse().ok()?, microseconds.parse().ok()?))
}

/// The start time of a live process, read from the kernel; `Ok(None)` when
/// no process has that PID.
pub(crate) fn live_process_start(pid: u32) -> Result<Option<(u64, u32)>, String> {
    #[cfg(test)]
    crate::test_live_system::forbid("process start time (proc_pidinfo)");
    let process = libc::pid_t::try_from(pid).map_err(|_| "app-server daemon PID is invalid")?;
    // SAFETY: signal 0 only checks whether the process exists; nothing is sent.
    if unsafe { libc::kill(process, 0) } != 0
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    {
        return Ok(None);
    }
    let identity = crate::recovery_banner::ProcessIdentity::from_kernel(pid)?;
    parse_birth(&identity.birth_identity)
        .map(Some)
        .ok_or_else(|| "process start time is not in the macOS seconds:micros form".into())
}

#[cfg(test)]
#[path = "managed_app_server_daemon_probe.test.rs"]
mod tests;
