use crate::logger::{rotated_logs, DEFAULT_MAX_LOG_SIZE};
use std::io;
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};

/// Rotates the Monitor's logs from a short-lived child process.
///
/// The Brotli compressor's hasher alone needs 1 MiB (Q5) to 2 MiB (Q6) for
/// any log over a few KiB, and macOS keeps freed pages in a process's
/// footprint, so compressing in the daemon raised its footprint by about
/// 3 MB at every rotation. The daemon only compares sizes and starts
/// `monitor-logs --rotate`; the child holds the lifecycle and log locks the
/// daemon would have held, and exits.
pub struct DaemonLogRotationService;

impl DaemonLogRotationService {
    pub fn run_if_needed() {
        let paths: Vec<PathBuf> = rotated_logs().into_iter().map(|(path, _)| path).collect();
        let outcome = Self::run_if_needed_with(&paths, DEFAULT_MAX_LOG_SIZE, || {
            Command::new(std::env::current_exe()?)
                .args(["monitor-logs", "--rotate"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
        });
        if let Some(Err(cause)) = outcome {
            crate::logger::log(
                "WARN",
                "DAEMON",
                &format!("Log rotation child failed: {cause}"),
            );
        }
    }

    /// `None` when no log reached `max_size_bytes`; otherwise the child's
    /// result. A log that cannot be read is left to the child, which skips it.
    fn run_if_needed_with(
        logs: &[PathBuf],
        max_size_bytes: u64,
        rotate: impl FnOnce() -> io::Result<ExitStatus>,
    ) -> Option<Result<(), String>> {
        let due = logs.iter().any(|path| {
            std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.len() >= max_size_bytes)
        });
        if !due {
            return None;
        }
        Some(match rotate() {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(status.to_string()),
            Err(error) => Err(crate::storage::io_failure_cause::IoFailureCause::describe(
                "Log rotation child could not start",
                &error,
            )),
        })
    }
}

#[cfg(test)]
#[path = "daemon_log_rotation_service.test.rs"]
mod tests;
