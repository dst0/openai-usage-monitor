use super::{binding_mismatch::BindingMismatch, pending_target::PendingTarget};

/// Refuses, at the start of a recovery run, any target whose saved account
/// binding (a deferred owner or an auth-rotation target) is not the current
/// Desktop account. The error names which binding failed, never an account.
pub(super) fn validate_target_account_binding(
    targets: &[PendingTarget],
    ids: &[String],
    current_account: Option<&str>,
) -> Result<(), String> {
    for id in ids {
        if let Some(evidence) = targets
            .iter()
            .find(|target| target.id == *id)
            .and_then(|target| target.auth_rotation.as_ref())
        {
            if evidence.confirmed_after_stop
                && current_account != Some(evidence.target_account_id.as_str())
            {
                return Err(format!(
                    "Auth-rotation recovery belongs to a different Desktop account (binding={})",
                    binding_refusal(current_account, BindingMismatch::AuthRotationAccountDiffers)
                ));
            }
        }
        if let Some(target) = targets
            .iter()
            .find(|target| target.id == *id && target.awaiting_owner)
        {
            if current_account.is_none() || target.owner_account_id.as_deref() != current_account {
                return Err(format!(
                    "Deferred recovery belongs to a different Desktop account (binding={})",
                    binding_refusal(current_account, BindingMismatch::OwnerAccountDiffers)
                ));
            }
        }
    }
    Ok(())
}

/// The reason code for a run-start binding refusal: the account could not be
/// resolved at all, or it resolved to another account.
fn binding_refusal(current_account: Option<&str>, differs: BindingMismatch) -> &'static str {
    match current_account {
        None => "desktop_account_unverified",
        Some(_) => differs.code(),
    }
}

#[cfg(test)]
#[path = "target_account_binding.test.rs"]
mod tests;
