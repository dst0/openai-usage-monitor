use std::time::{Duration, Instant};

/// An unchanged `[AUDIT] Active ...` line is repeated at most this often.
pub const AUDIT_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Writes the daemon's active-account audit line when its content changes,
/// plus an hourly heartbeat, instead of on every tick.
#[derive(Default)]
pub struct DaemonAuditLog {
    last_key: Option<String>,
    last_written: Option<Instant>,
}

impl DaemonAuditLog {
    /// `key` identifies the unsanitized content (in memory only); returns
    /// true when the caller should write the line now.
    pub fn should_write(&mut self, key: String, now: Instant) -> bool {
        let heartbeat_due = self.last_written.is_none_or(|written| {
            now.saturating_duration_since(written) >= AUDIT_HEARTBEAT_INTERVAL
        });
        if self.last_key.as_deref() == Some(key.as_str()) && !heartbeat_due {
            return false;
        }
        self.last_key = Some(key);
        self.last_written = Some(now);
        true
    }
}

#[cfg(test)]
#[path = "daemon_audit_log.test.rs"]
mod tests;
