use super::daemon_tick_context::DaemonTickContext;
use super::daemon_tick_failure_reporter::DaemonTickFailureReporter;
use super::daemon_tick_service::DaemonTickService;
use super::daemon_watchdog::DaemonWatchdog;
use super::log_permissions_service::LogPermissionsService;
use super::log_redaction_service::LogRedactionService;
use crate::storage::{daemon_lock_path, load_accounts};
use chrono::Utc;
use fs2::FileExt;
use std::fs::OpenOptions;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub struct DaemonLoopService;

impl DaemonLoopService {
    /// Asks the watchdog whether to cut the poll interval short; reads the
    /// registry only once the minimum interval since the last tick passed.
    fn watchdog_wake_reason(
        watchdog: &DaemonWatchdog,
        context: &DaemonTickContext,
        failures: &DaemonTickFailureReporter,
        now: Instant,
    ) -> Option<&'static str> {
        if !watchdog.floor_elapsed(now) || failures.holds_watchdog() {
            return None;
        }
        let accounts_file = load_accounts().ok()?;
        watchdog.wake_reason(
            &accounts_file,
            context.backoff.has_active_hold(now),
            failures.holds_watchdog(),
            now,
            Utc::now().timestamp(),
            |window| !crate::switcher::detect_quota_blocked_user_threads_since(window).is_empty(),
        )
    }

    /// Writes collapsed tick-failure lines to the switcher log and, with a
    /// timestamp, to the daemon's stderr.
    fn report_tick_result(
        failures: &mut DaemonTickFailureReporter,
        error: Option<&str>,
        now: Instant,
    ) {
        for line in failures.observe(error, now) {
            let level = if error.is_some() { "ERROR" } else { "INFO" };
            crate::logger::log(level, "DAEMON", &line);
            LogRedactionService::eprint_background(&format!("{} {line}", Utc::now().to_rfc3339()));
        }
    }

    pub fn run() {
        std::env::set_var("CODEX_MONITOR_BACKGROUND", "1");
        if let Err(error) = LogPermissionsService::enforce() {
            LogRedactionService::eprint_background(&format!(
                "Daemon startup refused: monitor log permissions are unsafe ({error})"
            ));
            return;
        }
        LogRedactionService::print_background(
            "🚀 Starting Codex Usage Monitor & Switcher Daemon...",
        );
        let lock_path = daemon_lock_path();
        if let Some(parent) = lock_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let lock_file = match OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
        {
            Ok(file) => file,
            Err(error) => {
                LogRedactionService::eprint_background(&format!(
                    "Failed to open daemon lockfile: {error}"
                ));
                return;
            }
        };
        if lock_file.try_lock_exclusive().is_err() {
            LogRedactionService::eprint_background(&format!(
                "⚠️ Codex switcher daemon is already running (lock held at {}).",
                lock_path.display()
            ));
            return;
        }

        let mut deferred_recovery = crate::recovery::DeferredRecoveryService::new();
        let mut context = DaemonTickContext::default();
        let mut failures = DaemonTickFailureReporter::default();
        let mut watchdog = DaemonWatchdog::new(Instant::now(), Utc::now().timestamp());

        loop {
            let _ = crate::logger::rotate_all_logs(
                crate::logger::DEFAULT_MAX_LOG_SIZE,
                crate::logger::DEFAULT_MAX_ARCHIVES,
            );
            let tick_started = Instant::now();
            watchdog.tick_started(tick_started, Utc::now().timestamp());
            let result = DaemonTickService::run_in_loop(&mut context, tick_started);
            Self::report_tick_result(
                &mut failures,
                result.as_ref().err().map(String::as_str),
                Instant::now(),
            );
            watchdog.tick_finished(
                load_accounts().ok().as_ref(),
                result.is_ok_and(|report| report.retry_requested),
            );
            deferred_recovery.poll();

            let last_auth_mtime = auth_mtime();
            let interval_secs = load_accounts()
                .map(|accounts| accounts.settings.poll_interval_seconds.max(5))
                .unwrap_or(60);
            let sleep_start = Instant::now();
            let target_duration = Duration::from_secs(interval_secs);
            let mut watchdog_ticks = 0_u32;
            while sleep_start.elapsed() < target_duration {
                sleep(Duration::from_secs(1));
                deferred_recovery.poll();
                watchdog_ticks = watchdog_ticks.wrapping_add(1);
                let current_auth_mtime = auth_mtime();
                if current_auth_mtime != last_auth_mtime && current_auth_mtime.is_some() {
                    break;
                }
                if !watchdog_ticks.is_multiple_of(2) {
                    continue;
                }
                if let Some(reason) =
                    Self::watchdog_wake_reason(&watchdog, &context, &failures, Instant::now())
                {
                    crate::logger::log("INFO", "WATCHDOG", &format!("Immediate tick: {reason}"));
                    break;
                }
            }
        }
    }
}

fn auth_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(crate::storage::auth_json_path())
        .and_then(|metadata| metadata.modified())
        .ok()
}

#[cfg(test)]
#[path = "daemon_loop_service.test.rs"]
mod tests;
