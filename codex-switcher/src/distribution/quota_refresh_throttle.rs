use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The daemon sends at most one usage request per account in this interval,
/// whatever woke the tick (poll interval, auth-file change, watchdog).
pub const MIN_QUOTA_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

/// Per-account floor on the daemon's network quota refreshes. In memory and
/// owned by the daemon loop; one entry per configured account.
#[derive(Default)]
pub struct QuotaRefreshThrottle {
    last_attempt: HashMap<String, Instant>,
}

impl QuotaRefreshThrottle {
    /// True, and records the attempt, when `account_id` may be refreshed now.
    pub fn admit(&mut self, account_id: &str, now: Instant) -> bool {
        let due = self
            .last_attempt
            .get(account_id)
            .is_none_or(|last| now.saturating_duration_since(*last) >= MIN_QUOTA_REFRESH_INTERVAL);
        if due {
            self.last_attempt.insert(account_id.to_string(), now);
        }
        due
    }

    /// True when `account_id` was admitted at exactly `at` (this tick).
    pub fn refreshed_at(&self, account_id: &str, at: Instant) -> bool {
        self.last_attempt.get(account_id) == Some(&at)
    }

    /// Drops accounts no longer configured so the map stays bounded.
    pub fn retain_accounts<'a>(&mut self, ids: impl Iterator<Item = &'a str>) {
        let keep: std::collections::HashSet<&str> = ids.collect();
        self.last_attempt.retain(|id, _| keep.contains(id.as_str()));
    }

    #[cfg(test)]
    pub fn tracked(&self) -> usize {
        self.last_attempt.len()
    }
}

#[cfg(test)]
#[path = "quota_refresh_throttle.test.rs"]
mod tests;
