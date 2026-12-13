use std::fmt;

/// Which part of the Desktop account binding that guards a recovery dispatch
/// could not be verified or disagreed. Codes and details never contain an
/// account, email, task, or token, so they can be logged as a reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum BindingMismatch {
    /// `accounts.json` could not be read.
    AccountsFileUnreadable,
    /// The active `auth.json` could not be read.
    AuthFileUnreadable,
    /// The live auth does not resolve to exactly one saved account. The
    /// detail is the registry's own fixed refusal (authentication mode,
    /// provider account ID, JWT email claims, or a token saved under another
    /// account).
    ActiveAuthUnresolved(String),
    /// The live auth resolved, but the registry names no active account.
    ActiveAccountUnset,
    /// The window helper that inspects the ChatGPT process is not installed.
    WindowHelperUnavailable,
    /// Not exactly one ChatGPT main process runs.
    DesktopProcessNotSingle,
    /// The ChatGPT main process could not be inspected.
    DesktopProcessUnreadable,
    /// No readable Desktop session marker exists.
    DesktopSessionMissing,
    /// The session marker names an account the registry does not hold.
    DesktopSessionUnknownAccount,
    /// The session marker was written for a different CLI auth account.
    DesktopSessionAuthDiffers,
    /// The session marker belongs to another ChatGPT process or lifetime.
    DesktopSessionProcessDiffers,
    /// The ChatGPT process changed while the binding was read.
    DesktopProcessChanged,
    /// The binding is verified but differs from the deferred target's owner.
    OwnerAccountDiffers,
    /// The binding differs from the account an auth-rotation retry is for.
    AuthRotationAccountDiffers,
    /// The live auth no longer matches the account the operation started on.
    StartAccountChanged,
    /// The ChatGPT process is no longer the one the operation started on.
    StartProcessChanged,
}

impl BindingMismatch {
    pub(super) fn code(&self) -> &'static str {
        match self {
            Self::AccountsFileUnreadable => "accounts_file_unreadable",
            Self::AuthFileUnreadable => "auth_file_unreadable",
            Self::ActiveAuthUnresolved(_) => "active_auth_unresolved",
            Self::ActiveAccountUnset => "active_account_unset",
            Self::WindowHelperUnavailable => "window_helper_unavailable",
            Self::DesktopProcessNotSingle => "desktop_process_not_single",
            Self::DesktopProcessUnreadable => "desktop_process_unreadable",
            Self::DesktopSessionMissing => "desktop_session_missing",
            Self::DesktopSessionUnknownAccount => "desktop_session_unknown_account",
            Self::DesktopSessionAuthDiffers => "desktop_session_auth_differs",
            Self::DesktopSessionProcessDiffers => "desktop_session_process_differs",
            Self::DesktopProcessChanged => "desktop_process_changed",
            Self::OwnerAccountDiffers => "owner_account_differs",
            Self::AuthRotationAccountDiffers => "auth_rotation_account_differs",
            Self::StartAccountChanged => "start_account_changed",
            Self::StartProcessChanged => "start_process_changed",
        }
    }
}

impl fmt::Display for BindingMismatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())?;
        if let Self::ActiveAuthUnresolved(detail) = self {
            write!(formatter, " ({detail})")?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "binding_mismatch.test.rs"]
mod tests;
