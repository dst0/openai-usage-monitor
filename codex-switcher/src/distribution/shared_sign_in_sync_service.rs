use super::desktop_binding_refusal::DesktopBindingRefusal;
use super::log_redaction_service::LogRedactionService;
use super::shared_sign_in::SharedSignIn;
use crate::models::AccountsFile;

/// Binds a live sign-in that Desktop can move between workspaces: its
/// selected workspace's account becomes active with the live tokens, and every
/// other workspace of the sign-in keeps the live refresh token.
pub struct SharedSignInSyncService;

impl SharedSignInSyncService {
    /// Saves the live tokens; `Ok(false)` means nothing changed.
    pub fn sync(
        accounts_file: &mut AccountsFile,
        sign_in: &SharedSignIn,
    ) -> Result<bool, DesktopBindingRefusal> {
        let binding = sign_in.binding(&accounts_file.accounts)?;
        let mut changed =
            sign_in.share_refresh_token(&mut accounts_file.accounts, &binding.siblings);
        let index = match binding.selected {
            Some(index) => index,
            None => {
                Self::add_selected_workspace(accounts_file, sign_in);
                changed = true;
                accounts_file.accounts.len() - 1
            }
        };
        let account = &mut accounts_file.accounts[index];
        if account.tokens != *sign_in.live() {
            account.tokens = sign_in.live().clone();
            account.last_error = None;
            changed = true;
        }
        if account.email != sign_in.email() {
            account.email = sign_in.email().to_string();
            changed = true;
        }
        if let Some(plan) = sign_in.plan().filter(|plan| account.plan_type != *plan) {
            account.plan_type = plan.to_string();
            changed = true;
        }
        if account.account_id != sign_in.workspace() {
            account.account_id = sign_in.workspace().to_string();
            changed = true;
        }
        if accounts_file.active_account_id.as_deref() != Some(account.id.as_str()) {
            accounts_file.active_account_id = Some(account.id.clone());
            changed = true;
        }
        Ok(changed)
    }

    /// Why the registry does not hold this sign-in as its active account
    /// with exactly the live tokens, or `None` when it does.
    pub fn binding_refusal(
        accounts_file: &AccountsFile,
        sign_in: &SharedSignIn,
    ) -> Option<DesktopBindingRefusal> {
        let binding = match sign_in.binding(&accounts_file.accounts) {
            Ok(binding) => binding,
            Err(refusal) => return Some(refusal),
        };
        let Some(selected) = binding.selected.map(|index| &accounts_file.accounts[index]) else {
            return Some(DesktopBindingRefusal::TokenNotSaved);
        };
        let Some(active_id) = accounts_file.active_account_id.as_deref() else {
            return Some(DesktopBindingRefusal::NoActiveAccount);
        };
        // The first entry with the active id is the active account.
        let active = accounts_file
            .accounts
            .iter()
            .find(|account| account.id == active_id);
        (!active.is_some_and(|active| std::ptr::eq(active, selected))
            || selected.tokens != *sign_in.live())
        .then_some(DesktopBindingRefusal::ActiveAccountDiffers)
    }

    fn add_selected_workspace(accounts_file: &mut AccountsFile, sign_in: &SharedSignIn) {
        let email = sign_in.email().to_string();
        let workspace = sign_in.workspace().to_string();
        let id = crate::setup::build_predictable_account_id(&email, &workspace);
        let name = email.split('@').next().map(ToString::to_string);
        let plan = sign_in.plan().unwrap_or("team").to_string();
        let priority = (accounts_file.accounts.len() + 1) as i32;
        accounts_file.accounts.push(crate::setup::new_account(
            id.clone(),
            name,
            (email, plan, workspace),
            sign_in.live().clone(),
            priority,
        ));
        LogRedactionService::print_background(&format!(
            "✨ Auto-saved workspace '{id}' of the active ChatGPT sign-in"
        ));
    }
}
