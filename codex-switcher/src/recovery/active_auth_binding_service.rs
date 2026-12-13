use super::binding_mismatch::BindingMismatch;
use crate::storage;

pub(super) struct ActiveAuthBindingService;

impl ActiveAuthBindingService {
    /// During a Desktop restart the auth file is committed before the CLI
    /// registry is updated. Resolve the actual auth identity uniquely instead
    /// of relying on an active-account pointer that can lag the transaction.
    pub(super) fn current() -> Option<String> {
        Self::current_checked().ok()
    }

    /// The same account, or which part failed: the registry, the auth file,
    /// or the reconciliation of the auth's provider ID, JWT email, and token
    /// ownership (its own fixed refusal, which names no identity).
    pub(super) fn current_checked() -> Result<String, BindingMismatch> {
        Self::resolve(
            storage::load_accounts().map_err(|_| BindingMismatch::AccountsFileUnreadable)?,
            storage::read_active_auth_json().map_err(|_| BindingMismatch::AuthFileUnreadable)?,
        )
    }

    pub(super) fn resolve(
        mut accounts: crate::models::AccountsFile,
        auth: crate::models::AuthJson,
    ) -> Result<String, BindingMismatch> {
        // Reconciliation validates provider, email and token ownership. This
        // copy resolves a rotated Desktop token without changing the registry.
        crate::switcher::ActiveAuthRegistrySyncService::reconcile(&mut accounts, &auth)
            .map_err(BindingMismatch::ActiveAuthUnresolved)?;
        accounts
            .active_account_id
            .ok_or(BindingMismatch::ActiveAccountUnset)
    }
}

#[cfg(test)]
#[path = "active_auth_binding_service.test.rs"]
mod tests;
