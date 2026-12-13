/// Why the daemon could not bind the live Desktop credentials to exactly one
/// registry account. Each code names a check, never an identity, so the
/// daemon's tick failure line says which rule refused without logging who.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopBindingRefusal {
    /// `auth.json` is in another mode, such as an API key.
    AuthModeNotChatGpt,
    /// Signed out, or the access token is blank.
    NoAccessToken,
    /// A token's email claim is missing its `@` or is a placeholder.
    TokenEmailUnusable,
    /// The ID and access tokens name different emails.
    TokenEmailsConflict,
    /// No registry account holds the live access or refresh token.
    TokenNotSaved,
    /// More than one registry account holds the live access or refresh token.
    TokenSavedUnderSeveralAccounts,
    /// The live token is saved under an account other than its own identity.
    TokenSavedUnderOtherAccount,
    /// Both live tokens rotated, and the token lacks the email and the known
    /// workspace that would prove which saved account it belongs to.
    RotatedTokenWithoutIdentityProof,
    /// The matched saved account has another email or workspace.
    SavedIdentityDiffers,
    /// No saved account matches and the token has no usable email to add one.
    UnknownAccountWithoutEmail,
    /// The registry names no active account.
    NoActiveAccount,
    /// The registry's active account is missing or holds other tokens.
    ActiveAccountDiffers,
    /// The active account holds these tokens under another email or workspace.
    ActiveAccountIdentityDiffers,
    /// A live token is saved under an account of the same email whose
    /// sign-in has another `login_owner_id`.
    LoginOwnerDiffers,
    /// `tokens.account_id` names another workspace than the access token.
    WorkspaceClaimsConflict,
}

impl DesktopBindingRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::AuthModeNotChatGpt => "auth_mode_not_chatgpt",
            Self::NoAccessToken => "no_access_token",
            Self::TokenEmailUnusable => "token_email_unusable",
            Self::TokenEmailsConflict => "token_emails_conflict",
            Self::TokenNotSaved => "token_not_saved",
            Self::TokenSavedUnderSeveralAccounts => "token_saved_under_several_accounts",
            Self::TokenSavedUnderOtherAccount => "token_saved_under_other_account",
            Self::RotatedTokenWithoutIdentityProof => "rotated_token_without_identity_proof",
            Self::SavedIdentityDiffers => "saved_identity_differs",
            Self::UnknownAccountWithoutEmail => "unknown_account_without_email",
            Self::NoActiveAccount => "no_active_account",
            Self::ActiveAccountDiffers => "active_account_differs",
            Self::ActiveAccountIdentityDiffers => "active_account_identity_differs",
            Self::LoginOwnerDiffers => "login_owner_differs",
            Self::WorkspaceClaimsConflict => "workspace_claims_conflict",
        }
    }

    /// Maps `oauth::consistent_jwt_email`'s refusal to its code.
    pub fn from_email_claim_error(error: &str) -> Self {
        if error == crate::oauth::TOKEN_EMAILS_CONFLICT {
            Self::TokenEmailsConflict
        } else {
            Self::TokenEmailUnusable
        }
    }
}
