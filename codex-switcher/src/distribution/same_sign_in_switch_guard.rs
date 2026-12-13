use super::distribution_plan::DistributionPlan;
use super::saved_identity::SavedIdentity;
use crate::models::{AccountConfig, AccountsFile};

/// Refuses to move `auth.json` between two workspaces of one ChatGPT sign-in.
/// Desktop selects a workspace through its bundled app-server, which exchanges
/// the sign-in's credentials for that workspace and which the Monitor cannot
/// reach. Writing another workspace's saved tokens instead would pair an older
/// access token with the sign-in's single-use refresh token, a state Desktop
/// was never seen to accept. The user switches the workspace in ChatGPT, and
/// the daemon follows the selected workspace.
pub struct SameSignInSwitchGuard;

impl SameSignInSwitchGuard {
    /// The pre-signal phase an automatic distribution's backoff keys on.
    pub const PHASE: &'static str = "same_sign_in_workspace";

    /// Checks both the CLI and the Desktop move of a distribution plan.
    pub fn plan_refusal(accounts: &AccountsFile, plan: &DistributionPlan) -> Option<String> {
        Self::refusal(
            accounts,
            plan.current_cli_id.as_deref(),
            plan.target_cli_id.as_deref(),
        )
        .or_else(|| {
            Self::refusal(
                accounts,
                plan.current_app_id.as_deref(),
                plan.target_app_id.as_deref(),
            )
        })
    }

    pub fn refusal(
        accounts: &AccountsFile,
        current: Option<&str>,
        target: Option<&str>,
    ) -> Option<String> {
        let find = |query: &str| {
            crate::switcher::resolve_target_account_idx(&accounts.accounts, query)
                .ok()
                .map(|index| &accounts.accounts[index])
        };
        let current = find(current?)?;
        let target = find(target?)?;
        // The message names no account: it reaches logs as well as the user.
        if !Self::same_sign_in(current, target) {
            return None;
        }
        Some(
            "The target account is another workspace of the active ChatGPT sign-in. Switch the \
             workspace in ChatGPT; the Monitor follows the selected workspace."
                .to_string(),
        )
    }

    /// Two saved accounts of one email in different workspaces whose tokens
    /// come from one sign-in: the same `login_owner_id`, or a shared refresh
    /// or ID token where neither names another login owner.
    pub fn same_sign_in(left: &AccountConfig, right: &AccountConfig) -> bool {
        let (Some(left_workspace), Some(right_workspace)) = (
            SavedIdentity::account_workspace(left),
            SavedIdentity::account_workspace(right),
        ) else {
            return false;
        };
        if left_workspace == right_workspace
            || !SavedIdentity::same_email(&left.email, &right.email)
        {
            return false;
        }
        let shared = |left: Option<&str>, right: Option<&str>| {
            left.is_some_and(|token| !token.trim().is_empty() && right == Some(token))
        };
        match (
            SavedIdentity::login_owner(&left.tokens),
            SavedIdentity::login_owner(&right.tokens),
        ) {
            (Some(left_owner), Some(right_owner)) => left_owner == right_owner,
            _ => {
                shared(
                    left.tokens.refresh_token.as_deref(),
                    right.tokens.refresh_token.as_deref(),
                ) || shared(
                    left.tokens.id_token.as_deref(),
                    right.tokens.id_token.as_deref(),
                )
            }
        }
    }
}

#[cfg(test)]
#[path = "same_sign_in_switch_guard.test.rs"]
mod tests;
