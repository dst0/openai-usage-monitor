use super::access_token_claims::AccessTokenClaims;
use super::desktop_binding_refusal::DesktopBindingRefusal;
use super::saved_identity::SavedIdentity;
use super::sign_in_binding::SignInBinding;
use crate::models::{AccountConfig, AuthTokens};

/// A live ChatGPT sign-in that Desktop 26.1209 and later can move between
/// the workspaces of one email. Desktop exchanges the sign-in's credentials
/// for the selected workspace: it rewrites the access token and
/// `tokens.account_id`, keeps the refresh token and `login_owner_id`, and may
/// keep an ID token that names the first workspace. The selected workspace
/// decides the registry account; the refresh and ID tokens may be saved under
/// every workspace of the same sign-in, and nowhere else.
pub struct SharedSignIn<'a> {
    live: &'a AuthTokens,
    email: &'a str,
    workspace: &'a str,
    login_owner: &'a str,
    claims: AccessTokenClaims,
}

impl<'a> SharedSignIn<'a> {
    /// Refuses a selected workspace that the access token contradicts.
    /// `Ok(None)` when the tokens carry no `login_owner_id` (older Desktop
    /// builds), no real email, or no workspace the access token confirms:
    /// then every token belongs to exactly one saved account.
    pub fn of(
        live: &'a AuthTokens,
        email: Option<&'a str>,
    ) -> Result<Option<Self>, DesktopBindingRefusal> {
        let claims = AccessTokenClaims::of(live);
        let workspace = live
            .account_id
            .as_deref()
            .and_then(SavedIdentity::real_workspace);
        if let (Some(selected), Some(claimed)) = (workspace, claims.workspace.as_deref()) {
            if selected != claimed {
                return Err(DesktopBindingRefusal::WorkspaceClaimsConflict);
            }
        }
        let (Some(email), Some(workspace), Some(login_owner)) = (
            email.filter(|email| SavedIdentity::real_email(email)),
            workspace.filter(|_| claims.workspace.is_some()),
            SavedIdentity::login_owner(live),
        ) else {
            return Ok(None);
        };
        Ok(Some(Self {
            live,
            email,
            workspace,
            login_owner,
            claims,
        }))
    }

    pub fn live(&self) -> &AuthTokens {
        self.live
    }

    pub fn email(&self) -> &str {
        self.email
    }

    pub fn workspace(&self) -> &str {
        self.workspace
    }

    /// The plan of the selected workspace, from the access token.
    pub fn plan(&self) -> Option<&str> {
        self.claims.plan.as_deref()
    }

    /// Finds the selected workspace's account and the other workspaces of
    /// this sign-in, refusing a live token saved under any other account.
    pub fn binding(
        &self,
        accounts: &[AccountConfig],
    ) -> Result<SignInBinding, DesktopBindingRefusal> {
        let mut binding = SignInBinding::default();
        for (index, account) in accounts.iter().enumerate() {
            let same_email = SavedIdentity::same_email(&account.email, self.email);
            let owner = SavedIdentity::login_owner(&account.tokens);
            let owner_differs = owner.is_some_and(|owner| owner != self.login_owner);
            let shares_access = !self.live.access_token.trim().is_empty()
                && account.tokens.access_token == self.live.access_token;
            let shares_sign_in = self.shares_sign_in_token(&account.tokens);
            let same_workspace =
                same_email && SavedIdentity::account_workspace(account) == Some(self.workspace);
            if same_workspace && binding.selected.is_none() {
                if self.user_differs(account) {
                    return Err(DesktopBindingRefusal::SavedIdentityDiffers);
                }
                if (shares_access || shares_sign_in) && owner_differs {
                    return Err(DesktopBindingRefusal::LoginOwnerDiffers);
                }
                binding.selected = Some(index);
                continue;
            }
            if shares_access {
                // An access token belongs to exactly one workspace.
                return Err(DesktopBindingRefusal::TokenSavedUnderOtherAccount);
            }
            if same_workspace {
                // A second saved account of the selected workspace is a
                // duplicate, never another workspace of this sign-in.
                if shares_sign_in {
                    return Err(DesktopBindingRefusal::TokenSavedUnderSeveralAccounts);
                }
                continue;
            }
            let same_sign_in =
                owner == Some(self.login_owner) || (owner.is_none() && shares_sign_in);
            if same_email && same_sign_in && !self.user_differs(account) {
                binding.siblings.push(index);
            } else if shares_sign_in {
                return Err(if same_email && owner_differs {
                    DesktopBindingRefusal::LoginOwnerDiffers
                } else {
                    DesktopBindingRefusal::TokenSavedUnderOtherAccount
                });
            }
        }
        Ok(binding)
    }

    /// Saves the live refresh token for every other workspace of this
    /// sign-in, and its `login_owner_id` where one is missing so the link
    /// survives the next rotation. A refresh token is single-use: a stale copy
    /// written back into `auth.json` later would be revoked. Each keeps its own
    /// access token, ID token, and workspace.
    pub fn share_sign_in(&self, accounts: &mut [AccountConfig], siblings: &[usize]) -> bool {
        let refresh = self
            .live
            .refresh_token
            .as_deref()
            .filter(|token| !token.trim().is_empty());
        let mut changed = false;
        for &index in siblings {
            let tokens = &mut accounts[index].tokens;
            if let Some(refresh) =
                refresh.filter(|refresh| tokens.refresh_token.as_deref() != Some(*refresh))
            {
                tokens.refresh_token = Some(refresh.to_string());
                changed = true;
            }
            if SavedIdentity::login_owner(tokens).is_none() {
                tokens
                    .extra
                    .insert("login_owner_id".into(), self.login_owner.into());
                changed = true;
            }
        }
        changed
    }

    fn shares_sign_in_token(&self, saved: &AuthTokens) -> bool {
        let same = |live: Option<&str>, saved: Option<&str>| {
            live.is_some_and(|token| !token.trim().is_empty() && saved == Some(token))
        };
        same(
            self.live.refresh_token.as_deref(),
            saved.refresh_token.as_deref(),
        ) || same(self.live.id_token.as_deref(), saved.id_token.as_deref())
    }

    fn user_differs(&self, account: &AccountConfig) -> bool {
        let saved = AccessTokenClaims::of(&account.tokens).user;
        saved
            .zip(self.claims.user.as_deref())
            .is_some_and(|(saved, live)| saved != live)
    }
}

#[cfg(test)]
#[path = "shared_sign_in.test.rs"]
mod tests;
