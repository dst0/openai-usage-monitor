use super::app_lifecycle::AppLifecycle;
use super::app_stop_error::AppStopError;
use super::desktop_app_session::DesktopAppSession;
use super::window_capture_mode::WindowCaptureMode;
use super::window_task_restore_phase::WindowTaskRestorePhase;
use crate::models::AuthJson;
use crate::storage::write_active_auth_json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

pub struct MockAppLifecycle {
    pub running: AtomicBool,
    pub running_probe_error: Mutex<Option<String>>,
    pub stop_calls: AtomicUsize,
    pub preflight_calls: AtomicUsize,
    pub launch_calls: AtomicUsize,
    pub recovery_calls: AtomicUsize,
    pub capture_calls: AtomicUsize,
    pub task_capture_calls: AtomicUsize,
    pub task_window_count: AtomicUsize,
    pub task_restore_calls: AtomicUsize,
    pub task_finish_calls: AtomicUsize,
    pub task_restore_sessions: Mutex<Vec<DesktopAppSession>>,
    pub task_events: Mutex<Vec<&'static str>>,
    pub task_capture_error: Mutex<Option<String>>,
    pub task_finish_error: Mutex<Option<String>>,
    pub restore_calls: AtomicUsize,
    pub rebind_calls: AtomicUsize,
    pub abort_calls: AtomicUsize,
    pub require_window_on_stability: Mutex<Option<bool>>,
    pub stop_error: Mutex<Option<String>>,
    pub preflight_error_on_call: Mutex<Option<(usize, String)>>,
    pub preflight_error: Mutex<Option<String>>,
    pub block_checkpoint_on_preflight_call: Mutex<Option<(usize, PathBuf)>>,
    pub block_checkpoint_on_stop_error: Mutex<Option<PathBuf>>,
    pub corrupt_manifest_after_stop: Mutex<Option<PathBuf>>,
    pub auth_after_stop: Mutex<Option<AuthJson>>,
    pub recovery_error: Mutex<Option<String>>,
    pub recovery_marker_path: Mutex<Option<PathBuf>>,
    pub recovery_marker_seen: Mutex<Option<DesktopAppSession>>,
    pub stop_observer: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pub launch_observer: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pub restore_observer: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pub recovery_observer: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pub launch_error: Mutex<Option<String>>,
    pub launch_error_on_call: Mutex<Option<(usize, String)>>,
    pub capture_error: Mutex<Option<String>>,
    pub process_inspection_error: Mutex<Option<String>>,
    pub process_inspection_error_after: Mutex<Option<(usize, String)>>,
    pub process_inspection_calls: AtomicUsize,
    pub change_process_birth_after_first_inspection: AtomicBool,
    pub change_process_birth_after_launch: AtomicBool,
    pub capture_mode: Mutex<WindowCaptureMode>,
    pub restore_error: Mutex<Option<String>>,
    pub rebind_error: Mutex<Option<String>>,
    pub stability_error: Mutex<Option<String>>,
    pub app_server_daemon_reports: AtomicUsize,
}

impl Default for MockAppLifecycle {
    fn default() -> Self {
        Self::new(true)
    }
}

impl MockAppLifecycle {
    pub fn new(running: bool) -> Self {
        Self {
            running: AtomicBool::new(running),
            running_probe_error: Mutex::new(None),
            stop_calls: AtomicUsize::new(0),
            preflight_calls: AtomicUsize::new(0),
            launch_calls: AtomicUsize::new(0),
            recovery_calls: AtomicUsize::new(0),
            capture_calls: AtomicUsize::new(0),
            task_capture_calls: AtomicUsize::new(0),
            task_window_count: AtomicUsize::new(0),
            task_restore_calls: AtomicUsize::new(0),
            task_finish_calls: AtomicUsize::new(0),
            task_restore_sessions: Mutex::new(Vec::new()),
            task_events: Mutex::new(Vec::new()),
            task_capture_error: Mutex::new(None),
            task_finish_error: Mutex::new(None),
            restore_calls: AtomicUsize::new(0),
            rebind_calls: AtomicUsize::new(0),
            abort_calls: AtomicUsize::new(0),
            require_window_on_stability: Mutex::new(None),
            stop_error: Mutex::new(None),
            preflight_error_on_call: Mutex::new(None),
            preflight_error: Mutex::new(None),
            block_checkpoint_on_preflight_call: Mutex::new(None),
            block_checkpoint_on_stop_error: Mutex::new(None),
            corrupt_manifest_after_stop: Mutex::new(None),
            auth_after_stop: Mutex::new(None),
            recovery_error: Mutex::new(None),
            recovery_marker_path: Mutex::new(None),
            recovery_marker_seen: Mutex::new(None),
            stop_observer: Mutex::new(None),
            launch_observer: Mutex::new(None),
            restore_observer: Mutex::new(None),
            recovery_observer: Mutex::new(None),
            launch_error: Mutex::new(None),
            launch_error_on_call: Mutex::new(None),
            capture_error: Mutex::new(None),
            process_inspection_error: Mutex::new(None),
            process_inspection_error_after: Mutex::new(None),
            process_inspection_calls: AtomicUsize::new(0),
            change_process_birth_after_first_inspection: AtomicBool::new(false),
            change_process_birth_after_launch: AtomicBool::new(false),
            capture_mode: Mutex::new(WindowCaptureMode::Captured),
            restore_error: Mutex::new(None),
            rebind_error: Mutex::new(None),
            stability_error: Mutex::new(None),
            app_server_daemon_reports: AtomicUsize::new(0),
        }
    }

    pub fn set_recovery_error(&self, err: impl Into<String>) {
        *self.recovery_error.lock().unwrap() = Some(err.into());
    }

    pub fn observe_recovery_marker(&self, path: PathBuf) {
        *self.recovery_marker_path.lock().unwrap() = Some(path);
    }

    pub fn observe_recovery(&self, observer: impl FnOnce() + Send + 'static) {
        *self.recovery_observer.lock().unwrap() = Some(Box::new(observer));
    }

    pub fn set_stop_error(&self, err: impl Into<String>) {
        *self.stop_error.lock().unwrap() = Some(err.into());
    }

    pub fn set_running_probe_error(&self, err: impl Into<String>) {
        *self.running_probe_error.lock().unwrap() = Some(err.into());
    }

    pub fn set_preflight_error_on_call(&self, call: usize, err: impl Into<String>) {
        *self.preflight_error_on_call.lock().unwrap() = Some((call, err.into()));
    }

    /// Fails every shutdown window preflight, as a denied Accessibility read does.
    pub fn set_preflight_error(&self, err: impl Into<String>) {
        *self.preflight_error.lock().unwrap() = Some(err.into());
    }

    pub fn block_checkpoint_at_preflight(&self, call: usize, path: PathBuf) {
        *self.block_checkpoint_on_preflight_call.lock().unwrap() = Some((call, path));
    }

    pub fn block_checkpoint_at_stop_error(&self, path: PathBuf) {
        *self.block_checkpoint_on_stop_error.lock().unwrap() = Some(path);
    }

    fn block_checkpoint(path: &PathBuf) {
        if path.exists() {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::create_dir(path).unwrap();
    }

    pub fn observe_stop(&self, observer: impl FnOnce() + Send + 'static) {
        *self.stop_observer.lock().unwrap() = Some(Box::new(observer));
    }

    pub fn observe_launch(&self, observer: impl FnOnce() + Send + 'static) {
        *self.launch_observer.lock().unwrap() = Some(Box::new(observer));
    }

    pub fn observe_restore(&self, observer: impl FnOnce() + Send + 'static) {
        *self.restore_observer.lock().unwrap() = Some(Box::new(observer));
    }

    pub fn set_launch_error(&self, err: impl Into<String>) {
        *self.launch_error.lock().unwrap() = Some(err.into());
    }

    pub fn set_launch_error_on_call(&self, call: usize, err: impl Into<String>) {
        *self.launch_error_on_call.lock().unwrap() = Some((call, err.into()));
    }

    pub fn set_capture_error(&self, err: impl Into<String>) {
        *self.capture_error.lock().unwrap() = Some(err.into());
    }

    pub fn set_process_inspection_error(&self, err: impl Into<String>) {
        *self.process_inspection_error.lock().unwrap() = Some(err.into());
    }

    pub fn set_process_inspection_error_after(&self, count: usize, err: impl Into<String>) {
        *self.process_inspection_error_after.lock().unwrap() = Some((count, err.into()));
    }

    pub fn change_process_birth_after_first_inspection(&self) {
        self.change_process_birth_after_first_inspection
            .store(true, Ordering::SeqCst);
    }

    pub fn change_process_birth_after_launch(&self) {
        self.change_process_birth_after_launch
            .store(true, Ordering::SeqCst);
    }

    pub fn set_capture_mode(&self, mode: WindowCaptureMode) {
        *self.capture_mode.lock().unwrap() = mode;
    }

    pub fn set_restore_error(&self, err: impl Into<String>) {
        *self.restore_error.lock().unwrap() = Some(err.into());
    }

    pub fn set_rebind_error(&self, err: impl Into<String>) {
        *self.rebind_error.lock().unwrap() = Some(err.into());
    }

    pub fn set_stability_error(&self, err: impl Into<String>) {
        *self.stability_error.lock().unwrap() = Some(err.into());
    }
}

impl AppLifecycle for MockAppLifecycle {
    fn is_app_running(&self) -> Result<bool, String> {
        if let Some(error) = self.running_probe_error.lock().unwrap().as_ref() {
            return Err(error.clone());
        }
        Ok(self.running.load(Ordering::SeqCst))
    }

    fn preflight_shutdown_windows(&self) -> Result<(), String> {
        let call = self.preflight_calls.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some((failure_call, path)) = self
            .block_checkpoint_on_preflight_call
            .lock()
            .unwrap()
            .as_ref()
        {
            if call == *failure_call {
                Self::block_checkpoint(path);
            }
        }
        if let Some((failure_call, error)) = self.preflight_error_on_call.lock().unwrap().as_ref() {
            if call == *failure_call {
                return Err(error.clone());
            }
        }
        if let Some(error) = self.preflight_error.lock().unwrap().as_ref() {
            return Err(error.clone());
        }
        Ok(())
    }

    fn stop_app(&self) -> Result<(), AppStopError> {
        self.stop_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.stop_error.lock().unwrap().clone() {
            if let Some(path) = self.block_checkpoint_on_stop_error.lock().unwrap().as_ref() {
                Self::block_checkpoint(path);
            }
            return Err(AppStopError::before(error));
        }
        self.running.store(false, Ordering::SeqCst);
        if let Some(auth) = self.auth_after_stop.lock().unwrap().as_ref() {
            write_active_auth_json(auth).map_err(AppStopError::after)?;
        }
        if let Some(path) = self.corrupt_manifest_after_stop.lock().unwrap().as_ref() {
            std::fs::write(path, b"invalid recovery manifest")
                .map_err(|error| AppStopError::after(error.to_string()))?;
        }
        if let Some(observer) = self.stop_observer.lock().unwrap().take() {
            observer();
        }
        Ok(())
    }

    fn launch_app(&self) -> Result<Vec<u32>, String> {
        let call = self.launch_calls.fetch_add(1, Ordering::SeqCst) + 1;
        self.task_events.lock().unwrap().push("launch");
        if let Some((failure_call, error)) = self.launch_error_on_call.lock().unwrap().as_ref() {
            if call == *failure_call {
                return Err(error.clone());
            }
        }
        if let Some(ref err) = *self.launch_error.lock().unwrap() {
            return Err(err.clone());
        }
        self.running.store(true, Ordering::SeqCst);
        if let Some(observer) = self.launch_observer.lock().unwrap().take() {
            observer();
        }
        self.process_inspection_calls.store(0, Ordering::SeqCst);
        if self
            .change_process_birth_after_launch
            .load(Ordering::SeqCst)
        {
            self.change_process_birth_after_first_inspection
                .store(true, Ordering::SeqCst);
        }
        Ok(vec![9999])
    }

    fn inspect_process(
        &self,
        pid: u32,
    ) -> Result<super::window_restore_process_identity::ProcessIdentity, String> {
        if !self.running.load(Ordering::SeqCst) || pid != 9999 {
            return Err("Desktop process is absent".into());
        }
        let inspected = self.process_inspection_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.process_inspection_error.lock().unwrap().clone() {
            return Err(error);
        }
        if let Some((after, error)) = self.process_inspection_error_after.lock().unwrap().clone() {
            if inspected >= after {
                return Err(error);
            }
        }
        let birth = if inspected > 0
            && self
                .change_process_birth_after_first_inspection
                .load(Ordering::SeqCst)
        {
            "other-birth"
        } else {
            "123:456789"
        };
        super::window_restore_process_identity::ProcessIdentity::new(pid, birth)
    }

    fn capture_window_bounds(
        &self,
        _operation_id: &str,
        _targets: &[String],
        _reason: &str,
        preserve_window_bounds: bool,
    ) -> Result<WindowCaptureMode, String> {
        if !preserve_window_bounds {
            self.inspect_process(9999)?;
            return Ok(WindowCaptureMode::Skipped);
        }
        self.capture_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.capture_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(*self.capture_mode.lock().unwrap())
    }

    fn restore_window_bounds(
        &self,
        _pid: u32,
        _operation_id: &str,
        _reason: &str,
    ) -> Result<(), String> {
        self.restore_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(observer) = self.restore_observer.lock().unwrap().take() {
            observer();
        }
        if let Some(error) = self.restore_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(())
    }

    fn capture_window_tasks(&self) -> Result<(), String> {
        self.task_capture_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.task_capture_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(())
    }

    fn captured_window_task_count(&self) -> Result<usize, String> {
        Ok(self.task_window_count.load(Ordering::SeqCst))
    }

    fn restore_window_tasks(
        &self,
        bound: &super::desktop_app_session::DesktopAppSession,
        _phase: WindowTaskRestorePhase<'_>,
    ) {
        self.task_events.lock().unwrap().push("restore");
        self.task_restore_sessions
            .lock()
            .unwrap()
            .push(bound.clone());
        self.task_restore_calls.fetch_add(1, Ordering::SeqCst);
    }

    fn finish_window_tasks(&self) -> Result<(), String> {
        self.task_events.lock().unwrap().push("finish");
        self.task_finish_calls.fetch_add(1, Ordering::SeqCst);
        match self.task_finish_error.lock().unwrap().clone() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn rebind_banner(&self, _pid: u32) -> Result<(), String> {
        self.rebind_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.rebind_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(())
    }

    fn abort_recovery(&self) {
        self.abort_calls.fetch_add(1, Ordering::SeqCst);
    }

    fn recover_threads(&self, _targets: &[String]) -> Result<(), String> {
        self.recovery_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(path) = self.recovery_marker_path.lock().unwrap().as_ref() {
            *self.recovery_marker_seen.lock().unwrap() = DesktopAppSession::load(path);
        }
        let observer = self
            .recovery_observer
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(observer) = observer {
            observer();
        }
        if let Some(ref err) = *self.recovery_error.lock().unwrap() {
            return Err(err.clone());
        }
        Ok(())
    }

    fn verify_desktop_stable(&self, _pids: &[u32], require_window: bool) -> Result<(), String> {
        *self.require_window_on_stability.lock().unwrap() = Some(require_window);
        if let Some(ref err) = *self.stability_error.lock().unwrap() {
            return Err(err.clone());
        }
        Ok(())
    }

    fn notify_distribution_complete(&self) {}

    fn report_app_server_daemon_after_account_change(&self) {
        self.app_server_daemon_reports
            .fetch_add(1, Ordering::SeqCst);
    }
}
