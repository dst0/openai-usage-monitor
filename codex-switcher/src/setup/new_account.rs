use crate::models::{AccountConfig, AuthTokens};

/// A newly saved account with full quota until its first check.
/// `identity` is the email, plan, and workspace.
pub(crate) fn new_account(
    id: String,
    name: Option<String>,
    identity: (String, String, String),
    tokens: AuthTokens,
    priority: i32,
) -> AccountConfig {
    let (email, plan_type, account_id) = identity;
    AccountConfig {
        id,
        name,
        email,
        plan_type,
        account_id,
        tokens,
        enabled: true,
        priority,
        last_primary_percentage: 100.0,
        last_reset_time: None,
        last_reset_after_seconds: None,
        last_weekly_percentage: None,
        last_weekly_reset_time: None,
        last_weekly_reset_after_seconds: None,
        last_credits: None,
        last_error: None,
        last_checked: None,
        plan_multiplier: None,
        multiplier_is_manual: None,
        last_multiplier_checked: None,
        organization_name: None,
    }
}
