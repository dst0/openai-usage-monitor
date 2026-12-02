use super::quota_refresh_throttle::MIN_QUOTA_REFRESH_INTERVAL;
use crate::models::AccountsFile;
use std::time::{Duration, Instant};

/// No watchdog wake starts a full tick sooner than this after the previous
/// one started. A full tick sends a usage request for every enabled account
/// and rewrites `accounts.json` and the status file.
pub const MIN_WATCHDOG_TICK_INTERVAL: Duration = Duration::from_secs(30);

// A watchdog-woken tick must be able to refresh the account that woke it.
const _: () = assert!(MIN_WATCHDOG_TICK_INTERVAL.as_secs() >= MIN_QUOTA_REFRESH_INTERVAL.as_secs());

/// Decides when the daemon may cut its configured poll interval short.
///
/// A wake is useful only when the full tick could act on something it has
/// not already seen. The tick itself refreshes quota and runs the weekly
/// reset and distribution checks, so the registry it leaves behind has been
/// acted on. A depleted active account therefore wakes the loop only when
/// automatic switching can act (enabled, not held, no repeating tick failure)
/// and either another process changed the registry since the tick or the
/// tick asked for a retry (a deferred distribution). A quota-blocked task
/// wakes it only when its quota error is newer than the start of the last
/// tick that refreshed the active account's quota, because only such a tick
/// has seen it.
pub struct DaemonWatchdog {
    last_tick_started: Instant,
    pending_probe_since: i64,
    probe_since: i64,
    fingerprint_after_tick: Option<String>,
    retry_requested: bool,
}

impl DaemonWatchdog {
    pub fn new(now: Instant, now_unix: i64) -> Self {
        Self {
            last_tick_started: now,
            pending_probe_since: now_unix,
            probe_since: now_unix,
            fingerprint_after_tick: None,
            retry_requested: false,
        }
    }

    pub fn tick_started(&mut self, now: Instant, now_unix: i64) {
        self.last_tick_started = now;
        self.pending_probe_since = now_unix;
    }

    /// Records the registry the tick left behind (`None` if unreadable),
    /// whether the tick wants a prompt retry, and whether it refreshed the
    /// active account. A throttled tick saw only cached quota, so a task
    /// blocked before it started is still news.
    pub fn tick_finished(
        &mut self,
        registry: Option<&AccountsFile>,
        retry_requested: bool,
        active_refreshed: bool,
    ) {
        self.fingerprint_after_tick = registry.map(registry_fingerprint);
        self.retry_requested = retry_requested;
        if active_refreshed {
            self.probe_since = self.pending_probe_since;
        }
    }

    /// Cheap check that needs no registry read.
    pub fn floor_elapsed(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_tick_started) >= MIN_WATCHDOG_TICK_INTERVAL
    }

    /// Returns the wake reason, or `None` to keep sleeping. `blocked_since`
    /// receives the unix second from which quota errors are new and runs only
    /// when its answer can matter.
    pub fn wake_reason(
        &self,
        registry: &AccountsFile,
        distribution_held: bool,
        tick_failure_held: bool,
        now: Instant,
        blocked_since: impl FnOnce(i64) -> bool,
    ) -> Option<&'static str> {
        if !self.floor_elapsed(now) {
            return None;
        }
        let settings = &registry.settings;
        let switch_live = settings.auto_switch_enabled && !distribution_held;
        if !switch_live && !settings.auto_reset_weekly_enabled {
            return None;
        }
        if switch_live
            && !tick_failure_held
            && active_depleted(registry)
            && (self.retry_requested
                || self.fingerprint_after_tick.as_deref()
                    != Some(registry_fingerprint(registry).as_str()))
        {
            return Some("depleted active account with unseen registry change or pending retry");
        }
        blocked_since(self.probe_since).then_some("task blocked by quota since the last tick")
    }
}

/// The account the daemon tick treats as active: the saved pointer, else the
/// first configured account.
pub(super) fn tick_active_id(registry: &AccountsFile) -> Option<&str> {
    registry
        .active_account_id
        .as_deref()
        .or_else(|| registry.accounts.first().map(|account| account.id.as_str()))
}

fn active_depleted(registry: &AccountsFile) -> bool {
    let active_id = tick_active_id(registry);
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
            "{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}",
            account.id,
            account.email,
            account.plan_type,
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
