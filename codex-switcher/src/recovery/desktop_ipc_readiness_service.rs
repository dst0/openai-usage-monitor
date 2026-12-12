use super::{
    desktop_ipc::DesktopIpc, desktop_ipc_router_gate::DesktopIpcRouterGate,
    ipc_connect_failure::IpcConnectFailure,
};
use std::time::Duration;

/// How long the switch preflight waits for a running Desktop's IPC router.
pub(super) const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(30);
/// How long window restore waits for a relaunched Desktop's IPC router.
pub(super) const RELAUNCH_TIMEOUT: Duration = Duration::from_secs(90);

/// Checks Desktop's IPC router before a switch stops Desktop, and waits for
/// it after a relaunch, reporting at once a Desktop build that has none.
pub(super) struct DesktopIpcReadinessService<'a> {
    gate: &'a DesktopIpcRouterGate,
}

impl<'a> DesktopIpcReadinessService<'a> {
    pub(super) fn new(gate: &'a DesktopIpcRouterGate) -> Self {
        Self { gate }
    }

    /// Fails closed before Desktop is stopped: tasks it is running could
    /// not be resumed afterwards without a router that routes to their owner.
    pub(super) fn preflight_dispatch(&self, timeout: Duration) -> Result<(), String> {
        match DesktopIpc::connect_with_retry_gated(timeout, self.gate) {
            Ok(client) => {
                drop(client);
                crate::runtime_print!("RECOVERY_CHANNEL_CONFIRMED transport=desktop_ipc");
                Ok(())
            }
            Err(IpcConnectFailure::RouterAbsent(reason)) => Err(format!(
                "{reason}. To switch anyway, quit ChatGPT yourself (tasks it is running stop \
                 and are not resumed) and run the switch again"
            )),
            Err(failure) => Err(failure.to_string()),
        }
    }

    /// Before a restart whose only Desktop work is the window-task restore:
    /// the router must answer, or be proven absent, in which case the restore
    /// will go on without it. Any other failure blocks the restart.
    pub(super) fn preflight_window_restore(&self, timeout: Duration) -> Result<(), String> {
        match DesktopIpc::connect_with_retry_gated(timeout, self.gate) {
            Ok(client) => {
                drop(client);
                Ok(())
            }
            Err(IpcConnectFailure::RouterAbsent(_)) => Ok(()),
            Err(failure) => Err(failure.to_string()),
        }
    }

    /// Waits until a relaunched Desktop's router answers, so a task link is
    /// not dropped before Desktop loads. A Desktop build without a router has
    /// nothing to wait for: window restore then goes on at once and relies on
    /// its own link retries and Copy deeplink checks, which prove each window.
    pub(super) fn wait_for_window_restore(&self, timeout: Duration) -> Result<(), String> {
        match DesktopIpc::connect_with_retry_gated(timeout, self.gate) {
            Ok(client) => {
                drop(client);
                Ok(())
            }
            Err(IpcConnectFailure::RouterAbsent(reason)) => {
                crate::logger::log(
                    "WARN",
                    "RECOVERY",
                    &format!("WINDOW_RESTORE_WITHOUT_IPC_ROUTER reason={reason}"),
                );
                Ok(())
            }
            Err(failure) => Err(failure.to_string()),
        }
    }
}
