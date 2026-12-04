use super::log_redaction_service::LogRedactionService;
use std::time::{Duration, Instant};

/// A cause that keeps repeating is summarized at most this often.
pub const TICK_FAILURE_SUMMARY_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// Consecutive identical failures after which watchdog wakes stop until a
/// tick succeeds or fails differently. The configured poll interval and the
/// auth-file wakeup still run ticks.
pub const TICK_FAILURES_BEFORE_WATCHDOG_HOLD: u32 = 2;

/// Collapses repeated daemon tick failures into one cause line and periodic
/// counts, and tells the watchdog when a failure persists. It returns the
/// lines to write so the caller owns the log sinks and the clock.
#[derive(Default)]
pub struct DaemonTickFailureReporter {
    cause: Option<String>,
    consecutive: u32,
    unlogged: u32,
    last_logged: Option<Instant>,
}

impl DaemonTickFailureReporter {
    /// `error` is the tick's failure, or `None` after a successful tick.
    pub fn observe(&mut self, error: Option<&str>, now: Instant) -> Vec<String> {
        match error {
            Some(error) => self.failure(LogRedactionService::sanitize_text(error), now),
            None => self.success(),
        }
    }

    pub fn holds_watchdog(&self) -> bool {
        self.consecutive >= TICK_FAILURES_BEFORE_WATCHDOG_HOLD
    }

    fn failure(&mut self, cause: String, now: Instant) -> Vec<String> {
        if self.cause.as_deref() == Some(cause.as_str()) {
            self.consecutive = self.consecutive.saturating_add(1);
            let due = self.last_logged.is_none_or(|logged| {
                now.saturating_duration_since(logged) >= TICK_FAILURE_SUMMARY_INTERVAL
            });
            if !due {
                self.unlogged = self.unlogged.saturating_add(1);
                return Vec::new();
            }
            let line = format!(
                "Daemon tick still failing: {cause} (consecutive={} unlogged_repeats={})",
                self.consecutive,
                self.unlogged.saturating_add(1)
            );
            self.unlogged = 0;
            self.last_logged = Some(now);
            return vec![line];
        }
        let mut lines = self.close_streak("Daemon tick failure changed");
        lines.push(format!("Daemon tick failed: {cause}"));
        self.cause = Some(cause);
        self.consecutive = 1;
        self.unlogged = 0;
        self.last_logged = Some(now);
        lines
    }

    fn success(&mut self) -> Vec<String> {
        let lines = self.close_streak("Daemon tick recovered");
        *self = Self::default();
        lines
    }

    fn close_streak(&self, prefix: &str) -> Vec<String> {
        match &self.cause {
            Some(cause) => vec![format!(
                "{prefix} after consecutive={} failures (unlogged_repeats={}): {cause}",
                self.consecutive, self.unlogged
            )],
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "daemon_tick_failure_reporter.test.rs"]
mod tests;
