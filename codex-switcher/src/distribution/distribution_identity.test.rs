use super::distribution_coordinator::DistributionCoordinator;
use super::distribution_outcome::DistributionStatus;
use super::distribution_request::DistributionRequest;
use super::mock_app_lifecycle::MockAppLifecycle;
use super::test_account_spec::TestAccountSpec;
use super::test_helper::TestEnv;
use crate::storage::{load_accounts, read_active_auth_json, write_active_auth_json};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

#[test]
fn desktop_account_is_bound_before_recovery_waits() {
    let env = TestEnv::new("desktop_marker_before_recovery");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "cli",
                email: "cli@example.com",
                plan: "pro",
                sprint_pct: 80.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let observed = Arc::new(Mutex::new(None));
    let observed_in_recovery = observed.clone();
    let marker_path = env.home().join("desktop-app-session.json");
    let mock = Arc::new(MockAppLifecycle::new(true));
    mock.observe_recovery(move || {
        *observed_in_recovery.lock().unwrap() =
            super::desktop_app_session::DesktopAppSession::load(&marker_path);
    });

    DistributionCoordinator::with_lifecycle(mock)
        .execute(DistributionRequest::auto("quota_exhausted"))
        .unwrap();
    let session = observed.lock().unwrap().clone().unwrap();
    assert_eq!(session.account_id, "target@example.com:target");
    assert_eq!(
        session.cli_account_id.as_deref(),
        Some("target@example.com:target")
    );
    assert_eq!(
        session.process.as_ref().map(|process| process.pid),
        Some(9999)
    );
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("target@example.com:target")
    );
    let final_session = super::desktop_app_session::DesktopAppSession::load(
        &env.home().join("desktop-app-session.json"),
    )
    .unwrap();
    assert_eq!(
        final_session.cli_account_id.as_deref(),
        Some("target@example.com:target")
    );
    assert_eq!(
        read_active_auth_json()
            .unwrap()
            .tokens
            .unwrap()
            .account_id
            .as_deref(),
        Some("target")
    );
}

#[test]
fn stale_desktop_marker_cannot_drive_automatic_distribution() {
    let env = TestEnv::new("stale_desktop_marker_distribution");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let old_process =
        super::window_restore_process_identity::ProcessIdentity::new(9999, "122:456789").unwrap();
    super::desktop_app_session::DesktopAppSession::bound(
        "old@example.com:old",
        "old@example.com:old",
        old_process,
    )
    .save(&env.home().join("desktop-app-session.json"))
    .unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    let result = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"));

    assert!(result.is_err(), "a stale marker must fail closed");
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
    assert!(env.log_content().contains("desktop_identity_unverified"));
}

#[test]
fn explicit_app_restart_rejects_stale_desktop_marker_before_shutdown() {
    let env = TestEnv::new("explicit_stale_marker_repair");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                sprint_pct: 60.0,
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let stale =
        super::window_restore_process_identity::ProcessIdentity::new(9999, "122:456789").unwrap();
    super::desktop_app_session::DesktopAppSession::bound(
        "old@example.com:old",
        "old@example.com:old",
        stale,
    )
    .save(&env.home().join("desktop-app-session.json"))
    .unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    let request = DistributionRequest::user("explicit_app_repair")
        .with_preferred_app(Some("target".into()))
        .with_preferred_cli(Some("target".into()));
    assert!(DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(request)
        .is_err());
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    let marker = super::desktop_app_session::DesktopAppSession::load(
        &env.home().join("desktop-app-session.json"),
    )
    .unwrap();
    assert_eq!(marker.account_id, "old@example.com:old");
    assert_eq!(
        marker.cli_account_id.as_deref(),
        Some("old@example.com:old")
    );
    assert_eq!(marker.process.unwrap().birth_id, "122:456789");
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
    assert_eq!(
        read_active_auth_json()
            .unwrap()
            .tokens
            .unwrap()
            .account_id
            .as_deref(),
        Some("old")
    );
}

#[test]
fn cli_only_distribution_rejects_split_auth_without_mutation() {
    let env = TestEnv::new("cli_only_depleted_app");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let marker_path = env.home().join("desktop-app-session.json");
    let original = super::desktop_app_session::DesktopAppSession::load(&marker_path).unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    let request = DistributionRequest::user("menu_cli_target")
        .with_preferred_app(Some("old".into()))
        .with_preferred_cli(Some("target".into()))
        .with_allow_restart(false);
    assert!(DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(request)
        .is_err());
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    let updated = super::desktop_app_session::DesktopAppSession::load(&marker_path).unwrap();
    assert_eq!(updated, original);
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
    assert_eq!(
        read_active_auth_json()
            .unwrap()
            .tokens
            .unwrap()
            .account_id
            .as_deref(),
        Some("old")
    );
}

#[test]
fn automatic_cli_rotation_without_restart_rejects_split_auth() {
    let env = TestEnv::new("auto_cli_only");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let marker_path = env.home().join("desktop-app-session.json");
    let original = super::desktop_app_session::DesktopAppSession::load(&marker_path).unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    assert!(DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted").with_allow_restart(false))
        .is_err());
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    let updated = super::desktop_app_session::DesktopAppSession::load(&marker_path).unwrap();
    assert_eq!(updated, original);
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
    assert_eq!(
        read_active_auth_json()
            .unwrap()
            .tokens
            .unwrap()
            .account_id
            .as_deref(),
        Some("old")
    );
}

#[test]
fn stopped_desktop_distribution_keeps_app_marker_unbound() {
    let env = TestEnv::new("stopped_desktop_no_app_claim");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "app",
                email: "app@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "cli",
                email: "cli@example.com",
                plan: "pro",
                sprint_pct: 80.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        None,
    );
    let mock = Arc::new(MockAppLifecycle::new(false));
    let outcome = DistributionCoordinator::with_lifecycle(mock)
        .execute(DistributionRequest::auto("quota_exhausted"))
        .unwrap();
    assert_eq!(outcome.status, DistributionStatus::Success);
    assert_eq!(
        outcome.target_app_id.as_deref(),
        Some("app@example.com:app")
    );
    assert_eq!(
        outcome.target_cli_id.as_deref(),
        Some("app@example.com:app")
    );
    let marker = super::desktop_app_session::DesktopAppSession::load_checked(
        &env.home().join("desktop-app-session.json"),
    )
    .unwrap()
    .unwrap();
    assert_eq!(marker.account_id, "app@example.com:app");
    assert!(
        marker.process.is_none(),
        "a closed Desktop has no live APP identity"
    );
    assert_eq!(
        read_active_auth_json()
            .unwrap()
            .tokens
            .unwrap()
            .account_id
            .as_deref(),
        Some("app")
    );
}

#[test]
fn changed_desktop_auth_after_relaunch_blocks_recovery() {
    let env = TestEnv::new("cli_registry_rollback_after_relaunch");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "app",
                email: "app@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "cli",
                email: "cli@example.com",
                plan: "pro",
                sprint_pct: 80.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let prior_auth = read_active_auth_json().unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    mock.observe_launch(move || write_active_auth_json(&prior_auth).unwrap());
    let outcome = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"));
    assert!(!matches!(outcome, Ok(result) if result.status == DistributionStatus::Success));
    assert_eq!(mock.recovery_calls.load(Ordering::SeqCst), 0);
    assert!(
        !env.home().join("desktop-app-session.json").exists(),
        "mismatched Desktop auth must not retain a live target-account marker"
    );
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
    assert_eq!(
        read_active_auth_json()
            .unwrap()
            .tokens
            .unwrap()
            .account_id
            .as_deref(),
        Some("old")
    );
}

#[test]
fn app_retarget_without_restart_cannot_write_an_unbound_marker() {
    let env = TestEnv::new("no_restart_app_retarget");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                sprint_pct: 60.0,
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let marker_path = env.home().join("desktop-app-session.json");
    let original = std::fs::read(&marker_path).unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    let request = DistributionRequest::user("no_restart")
        .with_preferred_app(Some("target".into()))
        .with_allow_restart(false);
    assert!(DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(request)
        .is_err());
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    assert_eq!(std::fs::read(marker_path).unwrap(), original);
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
}

#[test]
fn unknown_cli_target_is_rejected_before_desktop_shutdown() {
    let env = TestEnv::new("invalid_cli_preflight");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "app",
                email: "app@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let marker_path = env.home().join("desktop-app-session.json");
    let original_marker = std::fs::read(&marker_path).unwrap();
    let original_auth = read_active_auth_json().unwrap().tokens.unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    let request = DistributionRequest::user("invalid_cli")
        .with_preferred_app(Some("app".into()))
        .with_preferred_cli(Some("missing-account".into()));
    assert!(DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(request)
        .is_err());
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    assert_eq!(mock.launch_calls.load(Ordering::SeqCst), 0);
    assert_eq!(std::fs::read(marker_path).unwrap(), original_marker);
    assert_eq!(
        read_active_auth_json().unwrap().tokens.unwrap(),
        original_auth
    );
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
}

#[test]
fn desktop_identity_change_before_transaction_prevents_auth_mutation() {
    let env = TestEnv::new("desktop_changed_before_lock");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let mock = Arc::new(MockAppLifecycle::new(true));
    mock.change_process_birth_after_first_inspection();
    assert!(DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"))
        .is_err());
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        load_accounts().unwrap().active_account_id.as_deref(),
        Some("old@example.com:old")
    );
}

#[test]
fn failed_desktop_marker_save_prevents_recovery_dispatch() {
    let env = TestEnv::new("marker_save_failure_no_dispatch");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let marker = env.home().join("desktop-app-session.json");
    let original = std::fs::read(&marker).unwrap();
    let backup = env.home().join("desktop-app-session-backup.json");
    std::fs::copy(&marker, &backup).unwrap();
    let mock = Arc::new(MockAppLifecycle::new(true));
    mock.observe_launch(move || {
        std::fs::remove_file(&marker).unwrap();
        std::os::unix::fs::symlink(&backup, &marker).unwrap();
    });
    let result = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"));
    assert!(!matches!(result, Ok(outcome) if outcome.status == DistributionStatus::Success));
    assert_eq!(mock.recovery_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        std::fs::read(env.home().join("desktop-app-session.json")).unwrap(),
        original
    );
}

#[test]
fn cli_binding_reconciliation_rejects_a_different_desktop_account() {
    let env = TestEnv::new("cli_binding_must_match_app");
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                sprint_pct: 60.0,
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "target",
                email: "target@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        Some("old"),
        Some("old"),
    );
    let marker = env.home().join("desktop-app-session.json");
    let original = std::fs::read(&marker).unwrap();
    let mock = MockAppLifecycle::new(true);
    let result =
        super::desktop_session_verification_service::DesktopSessionVerificationService::new(
            &mock,
            env.home(),
        )
        .reconcile_cli_binding("target@example.com:target");
    assert!(result.is_err());
    assert_eq!(std::fs::read(&marker).unwrap(), original);
}

fn three_account_env(name: &str, active_cli: Option<&str>, active_app: Option<&str>) -> TestEnv {
    let env = TestEnv::new(name);
    env.populate(
        vec![
            TestAccountSpec {
                id: "old",
                email: "old@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "app",
                email: "app@example.com",
                plan: "team",
                sprint_pct: 90.0,
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "cli",
                email: "cli@example.com",
                plan: "pro",
                sprint_pct: 80.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
        active_cli,
        active_app,
    );
    env
}

#[test]
fn a_committed_account_change_checks_the_app_server_daemon_once() {
    let _env = three_account_env("daemon_report_after_change", Some("old"), None);
    let mock = Arc::new(MockAppLifecycle::new(false));
    let outcome = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"))
        .unwrap();
    assert_eq!(outcome.status, DistributionStatus::Success);
    assert_ne!(outcome.target_cli_id, outcome.current_cli_id);
    assert_eq!(mock.app_server_daemon_reports.load(Ordering::SeqCst), 1);
}

#[test]
fn a_running_desktop_switch_checks_the_app_server_daemon_once() {
    let _env = three_account_env("daemon_report_running", Some("old"), Some("old"));
    let mock = Arc::new(MockAppLifecycle::new(true));
    let outcome = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"))
        .unwrap();
    assert_eq!(outcome.status, DistributionStatus::Success);
    assert!(outcome.restarted_desktop);
    assert_eq!(mock.app_server_daemon_reports.load(Ordering::SeqCst), 1);
}

#[test]
fn a_failed_account_change_does_not_check_the_app_server_daemon() {
    let _env = three_account_env("daemon_report_failed", Some("old"), Some("old"));
    let mock = Arc::new(MockAppLifecycle::new(true));
    *mock.stop_error.lock().unwrap() = Some("Desktop did not exit".into());
    let result = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"));
    let failed_at_stop = match result {
        Err(error) => error.contains("Desktop did not exit"),
        Ok(outcome) => outcome.status != DistributionStatus::Success,
    };
    assert!(failed_at_stop, "the switch must fail at the stop step");
    assert_eq!(mock.stop_calls.load(Ordering::SeqCst), 1);
    assert_eq!(mock.app_server_daemon_reports.load(Ordering::SeqCst), 0);
}

#[test]
fn an_already_optimal_distribution_does_not_check_the_app_server_daemon() {
    let _env = three_account_env("daemon_report_no_change", Some("app"), Some("app"));
    let mock = Arc::new(MockAppLifecycle::new(true));
    let outcome = DistributionCoordinator::with_lifecycle(mock.clone())
        .execute(DistributionRequest::auto("quota_exhausted"))
        .unwrap();
    assert_eq!(outcome.target_cli_id, outcome.current_cli_id);
    assert_eq!(mock.app_server_daemon_reports.load(Ordering::SeqCst), 0);
}
