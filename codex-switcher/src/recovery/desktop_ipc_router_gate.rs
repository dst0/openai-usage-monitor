use super::ipc_connect_failure::IpcConnectFailure;
use std::{
    cell::OnceCell,
    time::{Duration, SystemTime},
};

/// How long after its main process started Desktop may take to listen on its
/// IPC router socket. Builds that host the router (26.1120.50957 and earlier)
/// open it while starting, well within the 90 seconds every caller already
/// allowed a relaunched Desktop; ChatGPT 26.1209.22210 (38863) opens none. A
/// shorter grace could call a slow cold start of a router build absent.
pub(crate) const DESKTOP_IPC_ROUTER_STARTUP_GRACE: Duration = Duration::from_secs(90);

/// The reason code recovery, the switch preflight, and window restore report
/// when Desktop runs without an IPC router. A space, never a colon, follows
/// it: log redaction hides a `reason=` value whose first word has a colon.
pub(crate) const DESKTOP_IPC_ROUTER_ABSENT: &str = "DESKTOP_IPC_ROUTER_ABSENT";

type StartedAt = Box<dyn Fn() -> Option<SystemTime>>;
type Now = Box<dyn Fn() -> SystemTime>;

/// Decides whether waiting for Desktop's IPC router can still help.
///
/// A connection that finds no listener proves the router absent once
/// Desktop's single main process has run for the startup grace; before that,
/// or with no single running Desktop, the caller keeps its own startup wait.
/// One gate serves one wait: the first start time it finds is kept, so a
/// retry loop reads the process table once, not on every attempt.
pub(crate) struct DesktopIpcRouterGate {
    desktop_started_at: StartedAt,
    now: Now,
    found_start: OnceCell<SystemTime>,
}

impl DesktopIpcRouterGate {
    /// Reads the live process table, only when a connection found no
    /// listener.
    pub(crate) fn live() -> Self {
        Self::with_probes(live_desktop_started_at, SystemTime::now)
    }

    pub(crate) fn with_probes(
        desktop_started_at: impl Fn() -> Option<SystemTime> + 'static,
        now: impl Fn() -> SystemTime + 'static,
    ) -> Self {
        Self {
            desktop_started_at: Box::new(desktop_started_at),
            now: Box::new(now),
            found_start: OnceCell::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn fixed(started_at: Option<SystemTime>, now: SystemTime) -> Self {
        Self::with_probes(move || started_at, move || now)
    }

    /// Turns a `NoListener` failure into `RouterAbsent` when Desktop is past
    /// its startup grace; returns every other failure unchanged.
    pub(crate) fn judge(&self, failure: IpcConnectFailure) -> IpcConnectFailure {
        let IpcConnectFailure::NoListener(detail) = &failure else {
            return failure;
        };
        let Some(started) = self.started_at() else {
            return failure;
        };
        let Ok(age) = (self.now)().duration_since(started) else {
            return failure;
        };
        if age < DESKTOP_IPC_ROUTER_STARTUP_GRACE {
            return failure;
        }
        IpcConnectFailure::RouterAbsent(format!(
            "{DESKTOP_IPC_ROUTER_ABSENT} ChatGPT has run for {}s and nothing listens on its \
             IPC socket ({detail}), so this Desktop build has no IPC router and owner-routed \
             task recovery is unavailable",
            age.as_secs()
        ))
    }

    fn started_at(&self) -> Option<SystemTime> {
        if let Some(started) = self.found_start.get() {
            return Some(*started);
        }
        let started = (self.desktop_started_at)()?;
        Some(*self.found_start.get_or_init(|| started))
    }
}

/// The start time of the one running ChatGPT main process: `None` when there
/// is not exactly one, or when its kernel birth token (`seconds:micros`)
/// cannot be read.
pub(crate) fn desktop_started_at_from(
    main_pids: Result<Vec<u32>, String>,
    birth: impl Fn(u32) -> Result<String, String>,
) -> Option<SystemTime> {
    let pids = main_pids.ok()?;
    let [pid] = pids.as_slice() else {
        return None;
    };
    let birth = birth(*pid).ok()?;
    let (seconds, _) = birth.split_once(':')?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds.parse().ok()?))
}

fn live_desktop_started_at() -> Option<SystemTime> {
    desktop_started_at_from(crate::switcher::current_codex_app_pids_checked(), |pid| {
        crate::recovery_banner::ProcessIdentity::from_kernel(pid)
            .map(|identity| identity.birth_identity)
    })
}
