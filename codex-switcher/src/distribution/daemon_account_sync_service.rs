use super::desktop_binding_refusal::DesktopBindingRefusal;
use super::log_redaction_service::LogRedactionService;
use super::saved_identity::SavedIdentity;
use super::shared_sign_in::SharedSignIn;
use super::shared_sign_in_sync_service::SharedSignInSyncService;
use crate::models::{AccountConfig, AccountsFile, AuthJson, AuthTokens};
use crate::storage::{read_active_auth_json, update_accounts_atomically};

pub struct DaemonAccountSyncService;

impl DaemonAccountSyncService {
    pub fn active_auth_matches_registry(accounts_file: &AccountsFile, auth: &AuthJson) -> bool {
        Self::binding_refusal(accounts_file, auth).is_none()
    }

    /// The first rule that keeps `auth` from being the registry's active
    /// account with exactly these tokens, or `None` when it is.
    pub fn binding_refusal(
        accounts_file: &AccountsFile,
        auth: &AuthJson,
    ) -> Option<DesktopBindingRefusal> {
        let (auth_tokens, auth_email) = match usable_chatgpt_tokens(auth) {
            Ok(usable) => usable,
            Err(refusal) => return Some(refusal),
        };
        match SharedSignIn::of(auth_tokens, auth_email.as_deref()) {
            Err(refusal) => return Some(refusal),
            Ok(Some(sign_in)) => {
                return SharedSignInSyncService::binding_refusal(accounts_file, &sign_in)
            }
            Ok(None) => {}
        }
        let token_matches = accounts_file
            .accounts
            .iter()
            .filter(|account| tokens_overlap(&account.tokens, auth_tokens))
            .count();
        match token_matches {
            0 => return Some(DesktopBindingRefusal::TokenNotSaved),
            1 => {}
            _ => return Some(DesktopBindingRefusal::TokenSavedUnderSeveralAccounts),
        }
        let Some(active_id) = accounts_file.active_account_id.as_deref() else {
            return Some(DesktopBindingRefusal::NoActiveAccount);
        };
        // The first entry with the active id is the active account.
        let Some(active) = accounts_file
            .accounts
            .iter()
            .find(|account| account.id == active_id)
            .filter(|account| account.tokens == *auth_tokens)
        else {
            return Some(DesktopBindingRefusal::ActiveAccountDiffers);
        };
        (!identity_matches(
            active,
            auth_email.as_deref(),
            auth_tokens.account_id.as_deref(),
        ))
        .then_some(DesktopBindingRefusal::ActiveAccountIdentityDiffers)
    }

    pub fn verify_live_active_binding(accounts_file: &AccountsFile) -> Result<(), String> {
        let auth = read_active_auth_json()?;
        match Self::binding_refusal(accounts_file, &auth) {
            None => Ok(()),
            Some(refusal) => Err(format!(
                "Active Desktop credentials are not bound to one registry account (reason={})",
                refusal.code()
            )),
        }
    }

    pub fn sync_active_tokens_from_auth_obj(
        accounts_file: &mut AccountsFile,
        active_auth: &AuthJson,
    ) -> bool {
        Self::try_sync_active_tokens(accounts_file, active_auth).unwrap_or(false)
    }

    /// Saves the live Desktop tokens to their own registry account (adding a
    /// newly signed-in account) and makes it active. `Ok(false)` means
    /// nothing changed; `Err` names the rule that refused the tokens.
    pub fn try_sync_active_tokens(
        accounts_file: &mut AccountsFile,
        active_auth: &AuthJson,
    ) -> Result<bool, DesktopBindingRefusal> {
        let (auth_tokens, auth_email) = usable_chatgpt_tokens(active_auth)?;
        if let Some(sign_in) = SharedSignIn::of(auth_tokens, auth_email.as_deref())? {
            return SharedSignInSyncService::sync(accounts_file, &sign_in);
        }
        let (_, auth_plan) = crate::oauth::extract_jwt_metadata_from_tokens(auth_tokens);
        let auth_account_id = auth_tokens.account_id.as_deref();
        let matched_idx = crate::setup::find_existing_account_idx(
            &accounts_file.accounts,
            "",
            auth_email.as_deref().unwrap_or(""),
            auth_account_id.unwrap_or(""),
            auth_plan.as_deref(),
            Some(auth_tokens),
        );

        // A rotated token may still be saved against another account. Never let a
        // token-only match override the Desktop token's own account identity.
        let token_matches: Vec<usize> = accounts_file
            .accounts
            .iter()
            .enumerate()
            .filter_map(|(idx, account)| {
                tokens_overlap(&account.tokens, auth_tokens).then_some(idx)
            })
            .collect();
        if token_matches.len() > 1 {
            return Err(DesktopBindingRefusal::TokenSavedUnderSeveralAccounts);
        }

        if let Some(idx) = matched_idx {
            let candidate = &accounts_file.accounts[idx];
            let strong_identity_pair = auth_email.as_deref().is_some_and(SavedIdentity::real_email)
                && auth_account_id
                    .and_then(SavedIdentity::real_workspace)
                    .is_some_and(|workspace| {
                        SavedIdentity::account_workspace(candidate) == Some(workspace)
                    });
            if token_matches.is_empty() && !strong_identity_pair {
                return Err(DesktopBindingRefusal::RotatedTokenWithoutIdentityProof);
            }
            if token_matches.first().is_some_and(|matched| *matched != idx) {
                return Err(DesktopBindingRefusal::TokenSavedUnderOtherAccount);
            }
            if !identity_matches(candidate, auth_email.as_deref(), auth_account_id) {
                return Err(DesktopBindingRefusal::SavedIdentityDiffers);
            }
            let acc = &mut accounts_file.accounts[idx];
            let mut changed = false;
            if accounts_file.active_account_id.as_deref() != Some(&acc.id) {
                accounts_file.active_account_id = Some(acc.id.clone());
                changed = true;
            }
            if acc.tokens != *auth_tokens {
                acc.tokens = auth_tokens.clone();
                acc.last_error = None;
                changed = true;
            }
            if let Some(email) = auth_email {
                if acc.email != email {
                    acc.email = email;
                    changed = true;
                }
            }
            if let Some(plan) = auth_plan {
                if acc.plan_type != plan {
                    acc.plan_type = plan;
                    changed = true;
                }
            }
            if let Some(acc_id) = auth_account_id {
                if acc.account_id != acc_id {
                    acc.account_id = acc_id.to_string();
                    changed = true;
                }
            }
            return Ok(changed);
        }

        if auth_email
            .as_deref()
            .is_none_or(|email| !SavedIdentity::real_email(email))
        {
            return Err(DesktopBindingRefusal::UnknownAccountWithoutEmail);
        }
        if !token_matches.is_empty() {
            return Err(DesktopBindingRefusal::TokenSavedUnderOtherAccount);
        }

        let added_id = crate::setup::add_account_to_accounts_file(
            accounts_file,
            "",
            auth_tokens.clone(),
            false,
        );
        let added_email = accounts_file
            .accounts
            .iter()
            .find(|account| account.id == added_id)
            .map(|account| account.email.clone())
            .unwrap_or_else(|| auth_email.unwrap_or_else(|| added_id.clone()));
        LogRedactionService::print_background(&format!(
            "✨ Auto-saved newly logged-in account '{}' ({}) from Codex app",
            added_id, added_email
        ));
        crate::switcher::send_macos_notification(
            &format!("New Account Added: {added_id}"),
            &format!("Auto-saved {added_email} from Codex app"),
        );
        Ok(true)
    }

    pub fn sync_active_tokens(accounts_file: &mut AccountsFile) -> Result<bool, String> {
        Self::sync_active_tokens_with_hook(accounts_file, || Ok(()))
    }

    fn sync_active_tokens_with_hook(
        accounts_file: &mut AccountsFile,
        before_save: impl FnOnce() -> Result<(), String>,
    ) -> Result<bool, String> {
        before_save()?;
        let mut changed = false;
        let fresh = update_accounts_atomically(|registry| {
            // Re-read both registry and active auth under codex.lock. Browser
            // re-login's auth CAS and registry save take the same lock order.
            let active_auth = read_active_auth_json()?;
            let synced = Self::try_sync_active_tokens(registry, &active_auth);
            changed = synced == Ok(true);
            match Self::binding_refusal(registry, &active_auth) {
                None => Ok(()),
                // The sync's own refusal says more than the binding check it
                // left failing (an unsaved rotation reads as an unsaved token).
                Some(refusal) => Err(format!(
                    "Active Desktop credentials could not be uniquely synchronized (reason={})",
                    synced.err().unwrap_or(refusal).code()
                )),
            }
        })?;
        *accounts_file = fresh;
        Ok(changed)
    }

    pub fn cross_pollinate_organization_names(accounts: &mut [AccountConfig]) {
        let mut org_by_workspace = std::collections::HashMap::new();
        for account in accounts.iter() {
            if let Some(organization) = &account.organization_name {
                let workspace = account.account_id.trim();
                if !workspace.is_empty() && workspace != "default" {
                    org_by_workspace.insert(workspace.to_string(), organization.clone());
                }
            }
        }
        for account in accounts.iter_mut() {
            let workspace = account.account_id.trim();
            if account.organization_name.is_none()
                && !workspace.is_empty()
                && workspace != "default"
            {
                if let Some(organization) = org_by_workspace.get(workspace) {
                    account.organization_name = Some(organization.clone());
                }
            }
        }
    }
}

/// The live ChatGPT tokens and their one consistent email claim.
fn usable_chatgpt_tokens(
    auth: &AuthJson,
) -> Result<(&AuthTokens, Option<String>), DesktopBindingRefusal> {
    if auth.auth_mode.as_deref() != Some("chatgpt") {
        return Err(DesktopBindingRefusal::AuthModeNotChatGpt);
    }
    let tokens = auth
        .tokens
        .as_ref()
        .filter(|tokens| !tokens.access_token.trim().is_empty())
        .ok_or(DesktopBindingRefusal::NoAccessToken)?;
    let email = crate::oauth::consistent_jwt_email(tokens)
        .map_err(|error| DesktopBindingRefusal::from_email_claim_error(&error))?;
    Ok((tokens, email))
}

fn identity_matches(account: &AccountConfig, email: Option<&str>, workspace: Option<&str>) -> bool {
    let email_matches = email.is_none_or(|email| {
        !SavedIdentity::real_email(email)
            || !SavedIdentity::real_email(&account.email)
            || account.email.eq_ignore_ascii_case(email)
    });
    let workspace_matches = workspace.is_none_or(|workspace| {
        SavedIdentity::real_workspace(workspace).is_none_or(|workspace| {
            SavedIdentity::account_workspace(account).is_none_or(|stored| stored == workspace)
        })
    });
    email_matches && workspace_matches
}

fn tokens_overlap(left: &AuthTokens, right: &AuthTokens) -> bool {
    let same_refresh = right.refresh_token.as_deref().is_some_and(|token| {
        !token.trim().is_empty() && left.refresh_token.as_deref() == Some(token)
    });
    let same_access =
        !right.access_token.trim().is_empty() && left.access_token == right.access_token;
    same_refresh || same_access
}

#[cfg(test)]
#[path = "daemon_account_sync_service.test.rs"]
mod tests;
