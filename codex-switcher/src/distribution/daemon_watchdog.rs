use crate::models::AccountsFile;
use std::time::{Duration, Instant};

/// No watchdog wake starts a full tick sooner than this after the previous
/// one started. A full tick sends a usage request for every enabled account
/// and rewrites `accounts.json` and the status file.
pub const MIN_WATCHDOG_TICK_INTERVAL: Duration = Duration::from_secs(30);

/// Decides when the daemon may cut its configured poll interval short.
///
/// A wake is useful only when the full tick could act on something it has
/// not already seen. The tick itself refreshes quota and runs the weekly
/// reset and distribution checks, so the registry it leaves behind has been
/// acted on. A depleted active account therefore wakes the loop only when
/// automatic switching can act (enabled, not held) and either another process
/// changed the registry since the tick or the tick asked for a retry (a
/// deferred distribution). A quota-blocked task wakes it only when its quota
/// error is newer than the start of the last tick, because that is the only
/// new evidence the weekly reset or switch decision can use.
pub struct DaemonWatchdog {
    last_tick_started: Instant,
    last_tick_started_unix: i64,
    fingerprint_after_tick: Option<String>,
    retry_requested: bool,
}

impl DaemonWatchdog {
    pub fn new(now: Instant, now_unix: i64) -> Self {
        Self {
            last_tick_started: now,
            last_tick_started_unix: now_unix,
            fingerprint_after_tick: None,
            retry_requested: false,
        }
    }

    pub fn tick_started(&mut self, now: Instant, now_unix: i64) {
        self.last_tick_started = now;
        self.last_tick_started_unix = now_unix;
    }

    /// Records the registry the tick left behind (`None` if unreadable) and
    /// whether the tick wants a prompt retry.
    pub fn tick_finished(&mut self, registry: Option<&AccountsFile>, retry_requested: bool) {
        self.fingerprint_after_tick = registry.map(registry_fingerprint);
        self.retry_requested = retry_requested;
    }

    /// Cheap check that needs no registry read.
    pub fn floor_elapsed(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_tick_started) >= MIN_WATCHDOG_TICK_INTERVAL
    }

    /// Returns the wake reason, or `None` to keep sleeping. `blocked_since`
    /// receives the probe window in seconds (quota errors newer than the
    /// last tick's start) and runs only when its answer can matter.
    pub fn wake_reason(
        &self,
        registry: &AccountsFile,
        distribution_held: bool,
        tick_failure_held: bool,
        now: Instant,
        now_unix: i64,
        blocked_since: impl FnOnce(i64) -> bool,
    ) -> Option<&'static str> {
        if !self.floor_elapsed(now) || tick_failure_held {
            return None;
        }
        let settings = &registry.settings;
        let switch_live = settings.auto_switch_enabled && !distribution_held;
        if !switch_live && !settings.auto_reset_weekly_enabled {
            return None;
        }
        if switch_live
            && active_depleted(registry)
            && (self.retry_requested
                || self.fingerprint_after_tick.as_deref()
                    != Some(registry_fingerprint(registry).as_str()))
        {
            return Some("depleted active account with unseen registry change or pending retry");
        }
        let window = now_unix.saturating_sub(self.last_tick_started_unix).max(1);
        blocked_since(window).then_some("task blocked by quota since the last tick")
    }
}

fn active_depleted(registry: &AccountsFile) -> bool {
    let active_id = registry
        .active_account_id
        .as_deref()
        .or_else(|| registry.accounts.first().map(|account| account.id.as_str()));
    registry
        .accounts
        .iter()
        .find(|account| Some(account.id.as_str()) == active_id)
        .is_some_and(|account| {
            crate::strategy::is_account_depleted(
                account,
                registry.settings.switch_threshold_percent,
            )
        })
}

/// Everything a switch decision reads from the registry. In memory only.
pub(super) fn registry_fingerprint(registry: &AccountsFile) -> String {
    let settings = &registry.settings;
    let mut parts = vec![
        registry.active_account_id.clone().unwrap_or_default(),
        format!(
            "{}{}{}{}{}",
            settings.auto_switch_enabled,
            settings.auto_switch_business_only,
            settings.auto_switch_business_priority,
            settings.auto_reset_weekly_enabled,
            settings.switch_threshold_percent.to_bits()
        ),
    ];
    for account in &registry.accounts {
        parts.push(format!(
            "{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}",
            account.id,
            account.enabled,
            account.needs_relogin(),
            account.last_primary_percentage.to_bits(),
            account.last_weekly_percentage.map(f64::to_bits),
            account.last_credits,
            account.last_error,
            account.last_checked,
            account.plan_multiplier.map(f64::to_bits),
        ));
    }
    parts.join("\0")
}

#[cfg(test)]
#[path = "daemon_watchdog.test.rs"]
mod tests;
