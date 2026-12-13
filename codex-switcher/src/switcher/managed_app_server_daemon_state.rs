/// What the pid record of the Codex CLI's managed app-server daemon says
/// about the daemon now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ManagedAppServerDaemonState {
    /// No record, or the recorded process no longer runs with the recorded
    /// start time.
    NotRunning,
    /// The recorded process runs, and started at `started_at_secs`.
    Running { pid: u32, started_at_secs: u64 },
    /// The record could not be read or understood.
    Unknown(String),
}
