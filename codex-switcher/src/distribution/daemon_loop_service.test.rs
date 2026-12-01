use super::DaemonLoopService;
use crate::distribution::daemon_tick_context::DaemonTickContext;
use crate::distribution::daemon_tick_failure_reporter::DaemonTickFailureReporter;
use crate::distribution::daemon_watchdog::DaemonWatchdog;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

fn watchdog_long_ago() -> (DaemonWatchdog, Instant) {
    let start = Instant::now();
    let watchdog = DaemonWatchdog::new(start, chrono::Utc::now().timestamp() - 600);
    (watchdog, start + Duration::from_secs(600))
}

#[test]
fn invalid_registry_does_not_wake_or_probe() {
    let home = crate::storage::test_codex_home::TestCodexHome::new("watchdog-invalid");
    let path = home.path().join("accounts.json");
    std::fs::write(&path, b"invalid registry").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (watchdog, now) = watchdog_long_ago();
    assert_eq!(
        DaemonLoopService::watchdog_wake_reason(
            &watchdog,
            &DaemonTickContext::default(),
            &DaemonTickFailureReporter::default(),
            now,
        ),
        None
    );
}

#[test]
fn persistent_tick_failure_wakes_nothing_before_reading_the_registry() {
    // No TestCodexHome: reaching `load_accounts` here would panic in tests.
    let mut failures = DaemonTickFailureReporter::default();
    let start = Instant::now();
    failures.observe(Some("same cause"), start);
    failures.observe(Some("same cause"), start + Duration::from_secs(3));
    let (watchdog, now) = watchdog_long_ago();
    assert_eq!(
        DaemonLoopService::watchdog_wake_reason(
            &watchdog,
            &DaemonTickContext::default(),
            &failures,
            now
        ),
        None
    );
    let fresh = DaemonWatchdog::new(now, chrono::Utc::now().timestamp());
    assert_eq!(
        DaemonLoopService::watchdog_wake_reason(
            &fresh,
            &DaemonTickContext::default(),
            &DaemonTickFailureReporter::default(),
            now + Duration::from_secs(2),
        ),
        None,
        "inside the minimum interval the registry is not read either"
    );
}
