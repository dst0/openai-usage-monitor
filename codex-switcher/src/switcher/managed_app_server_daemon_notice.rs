use super::{
    managed_app_server_daemon_probe::{live_process_start, ManagedAppServerDaemonProbe},
    managed_app_server_daemon_state::ManagedAppServerDaemonState,
};
use std::time::{SystemTime, UNIX_EPOCH};

/// Names the Codex CLI's managed app-server daemon after an account switch
/// when it may still serve the previous account.
///
/// The daemon (`codex app-server --listen unix:// --managed-daemon`, started
/// by an interactive `codex` run or `codex app-server daemon start`) is not a
/// Desktop credential writer: Codex refuses to reload an `auth.json` that
/// belongs to another account, and writes refreshed tokens only by comparing
/// them with what it read, so it cannot overwrite the switched credentials.
/// It keeps the previous account's tokens until it restarts, so the switch
/// neither waits for it nor stops it: it says so, with the command that
/// restarts it, instead of leaving it unnoticed.
pub(crate) struct ManagedAppServerDaemonNotice;

impl ManagedAppServerDaemonNotice {
    /// The notice for `state` when the account changed at `switched_at_secs`,
    /// or `None` when no daemon started before the switch is running.
    pub(crate) fn after_account_change(
        state: &ManagedAppServerDaemonState,
        switched_at_secs: u64,
    ) -> Option<String> {
        match state {
            ManagedAppServerDaemonState::NotRunning => None,
            ManagedAppServerDaemonState::Running {
                started_at_secs, ..
            } if *started_at_secs >= switched_at_secs => None,
            ManagedAppServerDaemonState::Running { pid, .. } => Some(format!(
                "APP_SERVER_DAEMON_ON_PREVIOUS_ACCOUNT pid={pid}: the Codex app-server daemon \
                 started before this switch finished and may keep the previous account until \
                 it restarts; run \
                 `codex app-server daemon restart` to move Codex CLI sessions that use it to the \
                 new account (it lets running turns finish within its shutdown grace, then \
                 resumes its loaded tasks)"
            )),
            ManagedAppServerDaemonState::Unknown(reason) => Some(format!(
                "APP_SERVER_DAEMON_UNVERIFIED: could not check whether the Codex app-server \
                 daemon still uses the previous account ({reason}); `codex app-server daemon \
                 restart` makes it use the new one"
            )),
        }
    }

    /// Runs `report` only when the switch changed the active account.
    pub(crate) fn when_account_changed(
        previous: Option<&str>,
        target: &str,
        report: impl FnOnce(),
    ) {
        if previous != Some(target) {
            report();
        }
    }

    /// Checks the live daemon once the account change committed, and prints
    /// and logs the notice under `category` when there is one. Distribution
    /// calls it after its relaunch and recovery: a daemon started during them
    /// is named too, a harmless extra notice, while one started just before
    /// the commit is never missed.
    pub(crate) fn report_after_account_change(category: &str) {
        let probe =
            ManagedAppServerDaemonProbe::new(&crate::storage::codex_home(), live_process_start);
        Self::report(&probe.state(), now_secs(), category);
    }

    pub(crate) fn report(
        state: &ManagedAppServerDaemonState,
        switched_at_secs: u64,
        category: &str,
    ) {
        if let Some(notice) = Self::after_account_change(state, switched_at_secs) {
            crate::runtime_print!("⚠️ {notice}");
            crate::logger::log("WARN", category, &notice);
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "managed_app_server_daemon_notice.test.rs"]
mod tests;
