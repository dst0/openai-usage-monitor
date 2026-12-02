use super::daemon_tick_context::DaemonTickContext;
use super::daemon_tick_failure_reporter::DaemonTickFailureReporter;
use super::daemon_tick_report::DaemonTickReport;
use super::daemon_watchdog::{tick_active_id, DaemonWatchdog};
use crate::models::AccountsFile;
use std::time::Instant;

/// Joins the daemon loop's pacing state: the watchdog, the tick-failure
/// reporter, and what each tick tells them. The loop supplies the clock, the
/// registry reads, and the blocked-task probe, so one cycle is testable
/// without live state.
pub struct DaemonLoopPacer {
    watchdog: DaemonWatchdog,
    failures: DaemonTickFailureReporter,
}

impl DaemonLoopPacer {
    pub fn new(now: Instant, now_unix: i64) -> Self {
        Self {
            watchdog: DaemonWatchdog::new(now, now_unix),
            failures: DaemonTickFailureReporter::default(),
        }
    }

    pub fn tick_started(&mut self, now: Instant, now_unix: i64) {
        self.watchdog.tick_started(now, now_unix);
    }

    /// Records one tick. `registry_after` is the registry read after the tick
    /// (its own quota writes included). Returns the failure lines to log.
    pub fn tick_finished(
        &mut self,
        context: &DaemonTickContext,
        result: &Result<DaemonTickReport, String>,
        tick_started: Instant,
        registry_after: Option<&AccountsFile>,
        now: Instant,
    ) -> Vec<String> {
        let lines = self
            .failures
            .observe(result.as_ref().err().map(String::as_str), now);
        let active_refreshed = registry_after
            .and_then(tick_active_id)
            .is_some_and(|id| context.quota_throttle.refreshed_at(id, tick_started));
        self.watchdog.tick_finished(
            registry_after,
            result.as_ref().is_ok_and(|report| report.retry_requested),
            active_refreshed,
        );
        lines
    }

    /// Reads the registry and probes only once the minimum interval passed.
    pub fn wake_reason(
        &self,
        context: &DaemonTickContext,
        now: Instant,
        load_registry: impl FnOnce() -> Option<AccountsFile>,
        blocked_since: impl FnOnce(i64) -> bool,
    ) -> Option<&'static str> {
        if !self.watchdog.floor_elapsed(now) {
            return None;
        }
        let registry = load_registry()?;
        self.watchdog.wake_reason(
            &registry,
            context.backoff.has_active_hold(now),
            self.failures.holds_watchdog(),
            now,
            blocked_since,
        )
    }
}

#[cfg(test)]
#[path = "daemon_loop_pacer.test.rs"]
mod tests;
