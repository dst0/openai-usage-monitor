use super::app_stop_error::AppStopError;
use super::desktop_app_session::DesktopAppSession;
use super::window_capture_mode::WindowCaptureMode;
use super::window_restore_process_identity::ProcessIdentity;
use super::window_task_restore_phase::WindowTaskRestorePhase;

pub trait AppLifecycle: Send + Sync {
    fn is_app_running(&self) -> Result<bool, String>;
    fn preflight_shutdown_windows(&self) -> Result<(), String>;
    fn stop_app(&self) -> Result<(), AppStopError>;
    fn launch_app(&self) -> Result<Vec<u32>, String>;
    fn inspect_process(&self, pid: u32) -> Result<ProcessIdentity, String>;
    fn capture_window_bounds(
        &self,
        operation_id: &str,
        targets: &[String],
        reason: &str,
        preserve_window_bounds: bool,
    ) -> Result<WindowCaptureMode, String>;
    fn capture_window_tasks(&self) -> Result<(), String>;
    fn captured_window_task_count(&self) -> Result<usize, String>;
    fn restore_window_tasks(&self, bound: &DesktopAppSession, phase: WindowTaskRestorePhase<'_>);
    fn finish_window_tasks(&self) -> Result<(), String>;
    fn restore_window_bounds(
        &self,
        pid: u32,
        operation_id: &str,
        reason: &str,
    ) -> Result<(), String>;
    fn rebind_banner(&self, _pid: u32) -> Result<(), String> {
        Ok(())
    }
    fn abort_recovery(&self) {}
    fn recover_threads(&self, targets: &[String]) -> Result<(), String>;
    fn verify_desktop_stable(&self, pids: &[u32], require_window: bool) -> Result<(), String>;
    fn notify_distribution_complete(&self);
    /// Names the Codex CLI's managed app-server daemon when it may still
    /// serve the account the distribution replaced.
    fn report_app_server_daemon_after_account_change(&self);
}
