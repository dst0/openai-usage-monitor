use super::ManagedAppServerDaemonNotice;
use crate::distribution::LogRedactionService;
use crate::storage::test_codex_home::TestCodexHome;
use crate::switcher::managed_app_server_daemon_state::ManagedAppServerDaemonState;

const SWITCHED_AT: u64 = 1_800_000_000;

fn running(started_at_secs: u64) -> ManagedAppServerDaemonState {
    ManagedAppServerDaemonState::Running {
        pid: 4242,
        started_at_secs,
    }
}

fn switcher_log(home: &TestCodexHome) -> String {
    std::fs::read_to_string(home.path().join("log/switcher.log")).unwrap_or_default()
}

#[test]
fn a_daemon_started_before_the_switch_is_named_with_its_restart_command() {
    let notice =
        ManagedAppServerDaemonNotice::after_account_change(&running(SWITCHED_AT - 1), SWITCHED_AT)
            .expect("a daemon from before the switch keeps the previous account");
    assert!(
        notice.starts_with("APP_SERVER_DAEMON_ON_PREVIOUS_ACCOUNT pid=4242"),
        "{notice}"
    );
    assert!(notice.contains("may keep the previous account"), "{notice}");
    assert!(
        notice.contains("`codex app-server daemon restart`"),
        "{notice}"
    );
}

#[test]
fn no_daemon_or_one_started_after_the_switch_needs_no_notice() {
    for state in [
        ManagedAppServerDaemonState::NotRunning,
        running(SWITCHED_AT),
        running(SWITCHED_AT + 60),
    ] {
        assert_eq!(
            ManagedAppServerDaemonNotice::after_account_change(&state, SWITCHED_AT),
            None,
            "{state:?}"
        );
    }
}

#[test]
fn an_unreadable_record_is_reported_instead_of_ignored() {
    let state =
        ManagedAppServerDaemonState::Unknown("app-server daemon pid record is unsafe".into());
    let notice = ManagedAppServerDaemonNotice::after_account_change(&state, SWITCHED_AT).unwrap();
    assert!(
        notice.starts_with("APP_SERVER_DAEMON_UNVERIFIED"),
        "{notice}"
    );
    assert!(notice.contains("pid record is unsafe"), "{notice}");
}

#[test]
fn the_logged_notice_keeps_its_code_pid_and_command_through_redaction() {
    let home = TestCodexHome::new("daemon-notice");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    ManagedAppServerDaemonNotice::report(&running(SWITCHED_AT - 1), SWITCHED_AT, "SWITCH");
    let log = switcher_log(&home);
    assert!(
        log.contains("[WARN] [SWITCH] APP_SERVER_DAEMON_ON_PREVIOUS_ACCOUNT pid=4242"),
        "{log}"
    );
    assert!(log.contains("codex app-server daemon restart"), "{log}");
    let notice =
        ManagedAppServerDaemonNotice::after_account_change(&running(SWITCHED_AT - 1), SWITCHED_AT)
            .unwrap();
    assert_eq!(LogRedactionService::sanitize_text(&notice), notice);
}

#[test]
fn the_live_report_reads_the_test_home_and_stays_quiet_without_a_daemon() {
    let home = TestCodexHome::new("daemon-notice");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    ManagedAppServerDaemonNotice::report_after_account_change("SWITCH");
    assert!(!switcher_log(&home).contains("APP_SERVER_DAEMON"));
}

#[test]
fn only_a_switch_that_changed_the_account_checks_the_daemon() {
    let checks = std::cell::Cell::new(0);
    let report = || checks.set(checks.get() + 1);
    ManagedAppServerDaemonNotice::when_account_changed(Some("a:1"), "a:1", report);
    assert_eq!(
        checks.get(),
        0,
        "re-selecting the active account changes nothing"
    );
    ManagedAppServerDaemonNotice::when_account_changed(Some("a:1"), "b:2", report);
    ManagedAppServerDaemonNotice::when_account_changed(None, "b:2", report);
    assert_eq!(checks.get(), 2);
}

#[test]
fn the_live_report_names_an_unreadable_record() {
    let home = TestCodexHome::new("daemon-notice");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    // A record that cannot be read safely never reaches the kernel lookup.
    std::fs::create_dir_all(home.path().join("app-server-daemon/daemon.pid")).unwrap();
    ManagedAppServerDaemonNotice::report_after_account_change("SWITCH");
    let log = switcher_log(&home);
    assert!(
        log.contains("[WARN] [SWITCH] APP_SERVER_DAEMON_UNVERIFIED"),
        "{log}"
    );
}
