use crate::models::{AccountConfig, AccountStatusEntry, AccountsFile, StatusFile};
use chrono::Utc;

/// Builds the status file the Menu Bar app reads after each daemon tick.
pub(super) struct DaemonStatusFileBuilder;

impl DaemonStatusFileBuilder {
    pub(super) fn build(
        accounts_file: &AccountsFile,
        active: Option<&AccountConfig>,
        current_active_id: &str,
        cli_auth_file_id: Option<String>,
    ) -> StatusFile {
        let active = active.filter(|_| cli_auth_file_id.is_some());
        let auto_reset_status =
            crate::auto_reset::status_for_active(&accounts_file.settings, active);
        StatusFile {
            timestamp: Utc::now().to_rfc3339(),
            active_account_id: active.map(|_| current_active_id.to_string()),
            cli_auth_file_id,
            active_email: active.map(|account| account.email.clone()),
            active_plan: active.map(|account| account.plan_type.clone()),
            five_hour_percentage: active
                .map(|account| account.last_primary_percentage)
                .unwrap_or(100.0),
            weekly_percentage: active.and_then(|account| account.last_weekly_percentage),
            weekly_reset_time: active.and_then(|account| account.last_weekly_reset_time.clone()),
            weekly_reset_after_seconds: active
                .and_then(|account| account.last_weekly_reset_after_seconds),
            reset_time: active.and_then(|account| account.last_reset_time.clone()),
            reset_after_seconds: active.and_then(|account| account.last_reset_after_seconds),
            credits: active.and_then(|account| account.last_credits).unwrap_or(0),
            auto_switch_enabled: accounts_file.settings.auto_switch_enabled,
            auto_switch_business_only: accounts_file.settings.auto_switch_business_only,
            auto_switch_business_priority: accounts_file.settings.auto_switch_business_priority,
            auto_reset_weekly_enabled: accounts_file.settings.auto_reset_weekly_enabled,
            auto_reset_weekly_min_remaining_seconds: accounts_file
                .settings
                .auto_reset_weekly_min_remaining_seconds,
            auto_reset_state: auto_reset_status.state,
            auto_reset_reason: auto_reset_status.reason,
            auto_reset_last_event_at: auto_reset_status.last_event_at,
            plan_multiplier: active
                .map(|account| account.effective_multiplier())
                .unwrap_or(1.0),
            accounts: accounts_file
                .accounts
                .iter()
                .map(|account| {
                    Self::account_status_entry(
                        account,
                        active.is_some() && account.id == current_active_id,
                    )
                })
                .collect(),
        }
    }

    fn account_status_entry(account: &AccountConfig, is_active: bool) -> AccountStatusEntry {
        AccountStatusEntry {
            id: account.id.clone(),
            name: account.name.clone(),
            email: account.email.clone(),
            plan_type: account.plan_type.clone(),
            is_active,
            five_hour_percentage: account.last_primary_percentage,
            weekly_percentage: account.last_weekly_percentage,
            weekly_reset_time: account.last_weekly_reset_time.clone(),
            weekly_reset_after_seconds: account.last_weekly_reset_after_seconds,
            reset_time: account.last_reset_time.clone(),
            reset_after_seconds: account.last_reset_after_seconds,
            credits: account.last_credits.unwrap_or(0),
            error: account.last_error.clone(),
            plan_multiplier: account.effective_multiplier(),
            organization_name: account.organization_name.clone(),
        }
    }
}
