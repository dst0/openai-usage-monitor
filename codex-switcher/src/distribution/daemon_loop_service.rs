use super::daemon_loop_pacer::DaemonLoopPacer;
use super::daemon_tick_context::DaemonTickContext;
use super::daemon_tick_service::DaemonTickService;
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
    /// Writes tick-failure lines to the switcher log and, with a timestamp,
    /// to the daemon's stderr.
    fn log_tick_lines(lines: Vec<String>, failed: bool) {
        for line in lines {
            crate::logger::log(if failed { "ERROR" } else { "INFO" }, "DAEMON", &line);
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
        let mut pacer = DaemonLoopPacer::new(Instant::now(), Utc::now().timestamp());

        loop {
            let _ = crate::logger::rotate_all_logs(
                crate::logger::DEFAULT_MAX_LOG_SIZE,
                crate::logger::DEFAULT_MAX_ARCHIVES,
            );
            let tick_started = Instant::now();
            pacer.tick_started(tick_started, Utc::now().timestamp());
            let result = DaemonTickService::run_in_loop(&mut context, tick_started);
            let lines = pacer.tick_finished(
                &context,
                &result,
                tick_started,
                load_accounts().ok().as_ref(),
                Instant::now(),
            );
            Self::log_tick_lines(lines, result.is_err());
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
                if let Some(reason) = pacer.wake_reason(
                    &context,
                    Instant::now(),
                    || load_accounts().ok(),
                    |since| {
                        !crate::switcher::detect_quota_blocked_user_threads_after(since).is_empty()
                    },
                ) {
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
