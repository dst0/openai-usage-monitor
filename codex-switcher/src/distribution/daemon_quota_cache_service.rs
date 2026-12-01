use super::quota_refresh_throttle::QuotaRefreshThrottle;
use crate::models::{AccountConfig, AccountsFile};
use crate::quota::update_account_quota_cache_with_policy;
use crate::storage::update_accounts_atomically;
use std::collections::HashSet;
use std::time::Instant;

/// Refreshes and persists the daemon's per-account quota caches.
pub(super) struct DaemonQuotaCacheService;

impl DaemonQuotaCacheService {
    /// The loop passes its throttle so no account is polled more often than
    /// `MIN_QUOTA_REFRESH_INTERVAL`; one-shot refreshes pass `None`.
    pub(super) fn refresh(
        accounts_file: &mut AccountsFile,
        throttle: Option<&mut QuotaRefreshThrottle>,
        now: Instant,
    ) -> HashSet<String> {
        Self::refresh_with(
            accounts_file,
            throttle,
            now,
            update_account_quota_cache_with_policy,
        )
    }

    /// Returns the accounts whose quota this tick actually refreshed.
    pub(super) fn refresh_with(
        accounts_file: &mut AccountsFile,
        mut throttle: Option<&mut QuotaRefreshThrottle>,
        now: Instant,
        mut refresh: impl FnMut(&mut AccountConfig, bool),
    ) -> HashSet<String> {
        let mut refreshed = HashSet::new();
        if let Some(throttle) = throttle.as_deref_mut() {
            throttle.retain_accounts(
                accounts_file
                    .accounts
                    .iter()
                    .map(|account| account.id.as_str()),
            );
        }
        for account in &mut accounts_file.accounts {
            if !account.enabled {
                continue;
            }
            if let Some(throttle) = throttle.as_deref_mut() {
                if !throttle.admit(&account.id, now) {
                    continue;
                }
            }
            // The daemon may race with Desktop or a manual switch for any account.
            // Quota polling must never rotate a refresh token.
            refresh(account, false);
            refreshed.insert(account.id.clone());
        }
        refreshed
    }

    /// Copies quota fields of the accounts `copy_quota` selects from
    /// `updated` into `fresh`; organization names are copied for all.
    pub(super) fn merge(
        updated: &AccountsFile,
        fresh: &mut AccountsFile,
        copy_quota: impl Fn(&str) -> bool,
    ) {
        for updated_account in &updated.accounts {
            if let Some(account) = fresh
                .accounts
                .iter_mut()
                .find(|account| account.id == updated_account.id)
            {
                account.organization_name = updated_account.organization_name.clone();
                if !copy_quota(&updated_account.id) {
                    continue;
                }
                account.last_primary_percentage = updated_account.last_primary_percentage;
                account.last_reset_time = updated_account.last_reset_time.clone();
                account.last_reset_after_seconds = updated_account.last_reset_after_seconds;
                account.last_weekly_percentage = updated_account.last_weekly_percentage;
                account.last_weekly_reset_time = updated_account.last_weekly_reset_time.clone();
                account.last_weekly_reset_after_seconds =
                    updated_account.last_weekly_reset_after_seconds;
                account.last_credits = updated_account.last_credits;
                account.last_error = updated_account.last_error.clone();
                account.last_checked = updated_account.last_checked.clone();
                if updated_account.multiplier_is_manual != Some(true) {
                    account.plan_multiplier = updated_account.plan_multiplier;
                    account.last_multiplier_checked =
                        updated_account.last_multiplier_checked.clone();
                }
            }
        }
    }

    /// Saves only the refreshed accounts' quota, so a throttled account's
    /// tick-start copy cannot overwrite a newer write by another process, and
    /// then adopts the saved registry's quota for every other account.
    pub(super) fn persist_with_hook(
        updated: &mut AccountsFile,
        refreshed: &HashSet<String>,
        before_save: impl FnOnce() -> Result<(), String>,
    ) -> Result<AccountsFile, String> {
        before_save()?;
        let fresh = update_accounts_atomically(|fresh| {
            Self::merge(updated, fresh, |id| refreshed.contains(id));
            Ok(())
        })?;
        Self::merge(&fresh, updated, |id| !refreshed.contains(id));
        Ok(fresh)
    }
}

#[cfg(test)]
#[path = "daemon_quota_cache_service.test.rs"]
mod tests;
