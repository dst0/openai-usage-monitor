use crate::models::{AccountConfig, AuthTokens};

/// The identity parts the Monitor compares between live and saved
/// credentials. Placeholder emails and the `default` workspace never count.
pub struct SavedIdentity;

impl SavedIdentity {
    pub fn real_email(email: &str) -> bool {
        let email = email.trim();
        !email.is_empty()
            && email.contains('@')
            && !email.eq_ignore_ascii_case("user@openai.com")
            && !email.eq_ignore_ascii_case("current-user")
    }

    pub fn same_email(saved: &str, live: &str) -> bool {
        Self::real_email(saved)
            && Self::real_email(live)
            && saved.trim().eq_ignore_ascii_case(live.trim())
    }

    pub fn real_workspace(workspace: &str) -> Option<&str> {
        let workspace = workspace.trim();
        (!workspace.is_empty() && workspace != "default").then_some(workspace)
    }

    /// The token's workspace, or the account's own for legacy entries.
    pub fn account_workspace(account: &AccountConfig) -> Option<&str> {
        account
            .tokens
            .account_id
            .as_deref()
            .and_then(Self::real_workspace)
            .or_else(|| Self::real_workspace(&account.account_id))
    }

    /// The sign-in's `login_owner_id`, written by ChatGPT Desktop 26.1209
    /// and later. Every workspace Desktop selects inside one sign-in keeps it.
    pub fn login_owner(tokens: &AuthTokens) -> Option<&str> {
        tokens
            .extra
            .get("login_owner_id")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|owner| !owner.is_empty())
    }
}
