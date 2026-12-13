use super::binding_mismatch::BindingMismatch;
use crate::{
    distribution::{DesktopAppSession, SystemWindowRestoreBackend, WindowProcessValidationService},
    storage, switcher,
};

pub(super) struct DesktopAccountBindingService;

impl DesktopAccountBindingService {
    /// The CLI auth file may have been deliberately rotated after Desktop was
    /// launched. Accept only the managed Desktop session for this exact live
    /// ChatGPT process; an absent or stale session cannot authorize dispatch.
    /// Returns the verified Desktop account, or which check of it failed.
    pub(super) fn verified_checked(cli_account_id: &str) -> Result<String, BindingMismatch> {
        Self::verified_session(Some(cli_account_id)).map(|(account_id, _)| account_id)
    }

    pub(super) fn verified_process(
        cli_account_id: Option<&str>,
    ) -> Option<crate::distribution::WindowProcessIdentity> {
        let (account_id, process) = Self::verified_session(cli_account_id).ok()?;
        (Some(account_id.as_str()) == cli_account_id).then_some(process)
    }

    fn verified_session(
        cli_account_id: Option<&str>,
    ) -> Result<(String, crate::distribution::WindowProcessIdentity), BindingMismatch> {
        let mut backend = SystemWindowRestoreBackend::new()
            .map_err(|_| BindingMismatch::WindowHelperUnavailable)?;
        let accounts =
            storage::load_accounts().map_err(|_| BindingMismatch::AccountsFileUnreadable)?;
        verified_session_with(
            cli_account_id,
            switcher::current_codex_app_pids,
            |pid| WindowProcessValidationService::inspect(&mut backend, pid).ok(),
            || {
                DesktopAppSession::load_checked(
                    &storage::codex_home().join("desktop-app-session.json"),
                )
                .ok()
                .flatten()
            },
            |id| accounts.accounts.iter().any(|account| account.id == id),
        )
    }
}

#[cfg(test)]
fn verified_with(
    cli_account_id: Option<&str>,
    pids: impl FnMut() -> Vec<u32>,
    inspect: impl FnMut(u32) -> Option<crate::distribution::WindowProcessIdentity>,
    session: impl FnOnce() -> Option<DesktopAppSession>,
    known_account: impl FnOnce(&str) -> bool,
) -> Option<String> {
    verified_session_with(cli_account_id, pids, inspect, session, known_account)
        .map(|(account_id, _)| account_id)
        .ok()
}

#[cfg(test)]
fn verified_reason_with(
    cli_account_id: Option<&str>,
    pids: impl FnMut() -> Vec<u32>,
    inspect: impl FnMut(u32) -> Option<crate::distribution::WindowProcessIdentity>,
    session: impl FnOnce() -> Option<DesktopAppSession>,
    known_account: impl FnOnce(&str) -> bool,
) -> Result<String, BindingMismatch> {
    verified_session_with(cli_account_id, pids, inspect, session, known_account)
        .map(|(account_id, _)| account_id)
}

fn verified_session_with(
    cli_account_id: Option<&str>,
    mut pids: impl FnMut() -> Vec<u32>,
    mut inspect: impl FnMut(u32) -> Option<crate::distribution::WindowProcessIdentity>,
    session: impl FnOnce() -> Option<DesktopAppSession>,
    known_account: impl FnOnce(&str) -> bool,
) -> Result<(String, crate::distribution::WindowProcessIdentity), BindingMismatch> {
    let before_pids = pids();
    if before_pids.len() != 1 {
        return Err(BindingMismatch::DesktopProcessNotSingle);
    }
    let before = inspect(before_pids[0]).ok_or(BindingMismatch::DesktopProcessUnreadable)?;
    let session = session().ok_or(BindingMismatch::DesktopSessionMissing)?;
    if !known_account(&session.account_id) {
        return Err(BindingMismatch::DesktopSessionUnknownAccount);
    }
    if !session_cli_matches(&session, cli_account_id) {
        return Err(BindingMismatch::DesktopSessionAuthDiffers);
    }
    if !session_process_matches(&session, &before)
        || !session.matches_process_lifetime(&before.birth_id)
    {
        return Err(BindingMismatch::DesktopSessionProcessDiffers);
    }
    let after = inspect(before_pids[0]).ok_or(BindingMismatch::DesktopProcessUnreadable)?;
    if before != after || pids() != before_pids {
        return Err(BindingMismatch::DesktopProcessChanged);
    }
    Ok((session.account_id, before))
}

fn session_cli_matches(session: &DesktopAppSession, cli_account_id: Option<&str>) -> bool {
    cli_account_id.is_some() && session.cli_account_id.as_deref() == cli_account_id
}

fn session_process_matches(
    session: &DesktopAppSession,
    process: &crate::distribution::WindowProcessIdentity,
) -> bool {
    session.process.as_ref() == Some(process)
}

#[cfg(test)]
fn session_matches_binding(
    session: &DesktopAppSession,
    process: &crate::distribution::WindowProcessIdentity,
    cli_account_id: Option<&str>,
) -> bool {
    session_cli_matches(session, cli_account_id) && session_process_matches(session, process)
}

#[cfg(test)]
#[path = "desktop_account_binding_service.test.rs"]
mod tests;
