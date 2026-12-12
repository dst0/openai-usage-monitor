use super::{coordinate_automatic_distribution_with, CliAuthFileIdentityService};
use crate::distribution::daemon_quota_cache_service::DaemonQuotaCacheService;
use crate::distribution::daemon_status_file_builder::DaemonStatusFileBuilder;
use crate::distribution::distribution_executor::DistributionExecutor;
use crate::distribution::distribution_outcome::{DistributionOutcome, DistributionStatus};
use crate::distribution::distribution_request::DistributionRequest;
use crate::distribution::test_account_spec::TestAccountSpec;
use crate::distribution::test_helper::TestEnv;
use crate::models::{AccountsFile, Settings};
use crate::storage::test_codex_home::TestCodexHome;
use crate::storage::{read_active_auth_json, write_active_auth_json};
use std::sync::Mutex;

struct DaemonRecordingExecutor {
    requests: Mutex<Vec<DistributionRequest>>,
    status: DistributionStatus,
}

impl DaemonRecordingExecutor {
    fn new(status: DistributionStatus) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            status,
        }
    }

    fn requests(&self) -> Vec<DistributionRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl DistributionExecutor for DaemonRecordingExecutor {
    fn execute(&self, request: DistributionRequest) -> Result<DistributionOutcome, String> {
        self.requests.lock().unwrap().push(request.clone());
        if self.status == DistributionStatus::DeferredCooldown {
            return Ok(DistributionOutcome::deferred_cooldown(
                "op_daemon",
                request.trigger.as_str(),
                &request.reason,
                "cooldown",
            ));
        }
        Ok(DistributionOutcome::no_action(
            "op_daemon",
            request.trigger.as_str(),
            &request.reason,
            None,
            None,
            "no action",
        ))
    }
}

fn depleted_accounts(enabled: bool) -> AccountsFile {
    let settings = Settings {
        auto_switch_enabled: enabled,
        ..Settings::default()
    };
    AccountsFile {
        active_account_id: Some("active".to_string()),
        settings,
        accounts: vec![
            TestAccountSpec {
                id: "active",
                email: "active@example.com",
                plan: "plus",
                ..TestAccountSpec::default()
            }
            .build(),
            TestAccountSpec {
                id: "reserve",
                email: "reserve@example.com",
                plan: "team",
                sprint_pct: 100.0,
                ..TestAccountSpec::default()
            }
            .build(),
        ],
    }
}

#[test]
fn daemon_entrypoint_calls_executor_once_with_target_free_auto_request() {
    let executor = DaemonRecordingExecutor::new(DistributionStatus::NoActionNeeded);

    coordinate_automatic_distribution_with(&executor, &depleted_accounts(true), false).unwrap();

    let requests = executor.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].trigger.as_str(), "auto");
    assert_eq!(requests[0].reason, "quota_exhausted");
    assert!(requests[0].preferred_app_id.is_none());
    assert!(requests[0].preferred_cli_id.is_none());
}

#[test]
fn daemon_entrypoint_respects_disabled_and_weekly_suppression() {
    let executor = DaemonRecordingExecutor::new(DistributionStatus::NoActionNeeded);

    coordinate_automatic_distribution_with(&executor, &depleted_accounts(false), false).unwrap();
    coordinate_automatic_distribution_with(&executor, &depleted_accounts(true), true).unwrap();

    assert!(executor.requests().is_empty());
}

#[test]
fn daemon_entrypoint_returns_coordinator_cooldown_without_retry() {
    let executor = DaemonRecordingExecutor::new(DistributionStatus::DeferredCooldown);

    let outcome =
        coordinate_automatic_distribution_with(&executor, &depleted_accounts(true), false)
            .unwrap()
            .unwrap();

    assert_eq!(outcome.status, DistributionStatus::DeferredCooldown);
    assert_eq!(executor.requests().len(), 1);
}

#[test]
fn quota_merge_cannot_replay_stale_active_tokens_over_desktop_refresh() {
    let mut stale_poll = depleted_accounts(false);
    let mut latest_registry = depleted_accounts(false);
    stale_poll.accounts[0].tokens.access_token = "active-before-desktop-refresh".into();
    stale_poll.accounts[0].tokens.refresh_token = Some("old-refresh".into());
    stale_poll.accounts[0].last_primary_percentage = 17.0;
    stale_poll.accounts[1].tokens.access_token = "reserve-before-switch".into();
    stale_poll.accounts[1].tokens.refresh_token = Some("reserve-old-refresh".into());
    latest_registry.accounts[0].tokens.access_token = "active-after-desktop-refresh".into();
    latest_registry.accounts[0].tokens.refresh_token = Some("latest-refresh".into());
    latest_registry.accounts[1].tokens.access_token = "reserve-after-switch".into();
    latest_registry.accounts[1].tokens.refresh_token = Some("reserve-latest-refresh".into());

    DaemonQuotaCacheService::merge(&stale_poll, &mut latest_registry, |_| true);

    assert_eq!(latest_registry.accounts[0].last_primary_percentage, 17.0);
    assert_eq!(
        latest_registry.accounts[0].tokens.access_token,
        "active-after-desktop-refresh"
    );
    assert_eq!(
        latest_registry.accounts[0].tokens.refresh_token.as_deref(),
        Some("latest-refresh")
    );
    assert_eq!(
        latest_registry.accounts[1].tokens.access_token,
        "reserve-after-switch"
    );
    assert_eq!(
        latest_registry.accounts[1].tokens.refresh_token.as_deref(),
        Some("reserve-latest-refresh")
    );
}

#[test]
fn daemon_does_not_authorize_oauth_refresh_for_any_account() {
    let mut accounts = depleted_accounts(false);
    let mut observed = Vec::new();

    DaemonQuotaCacheService::refresh_with(
        &mut accounts,
        None,
        std::time::Instant::now(),
        |account, allow_refresh| {
            observed.push((account.id.clone(), allow_refresh));
            if allow_refresh {
                account.tokens.refresh_token = Some("rotated-by-monitor".into());
            }
        },
    );

    assert_eq!(
        observed,
        vec![("active".into(), false), ("reserve".into(), false)]
    );
    assert_eq!(
        accounts.accounts[0].tokens.refresh_token.as_deref(),
        Some("rt_active")
    );
    assert_eq!(
        accounts.accounts[1].tokens.refresh_token.as_deref(),
        Some("rt_reserve")
    );
}

#[test]
fn quota_save_cannot_overwrite_relogin_between_read_and_commit() {
    let test_home = TestCodexHome::new("daemon-relogin-interleave");
    let home = test_home.path().to_path_buf();

    let mut stale_poll = depleted_accounts(false);
    stale_poll.accounts[0].last_primary_percentage = 12.0;
    crate::storage::save_accounts(&stale_poll).unwrap();
    let mut relogged = stale_poll.clone();
    relogged.accounts[0].tokens.access_token = "new-browser-access".into();
    relogged.accounts[0].tokens.refresh_token = Some("new-browser-refresh".into());
    let refreshed = ["active".to_string()].into_iter().collect();
    let result = DaemonQuotaCacheService::persist_with_hook(&mut stale_poll, &refreshed, || {
        crate::storage::save_accounts(&relogged)
    });
    let final_registry = crate::storage::load_accounts().unwrap();
    std::fs::remove_dir_all(&home).unwrap();

    result.unwrap();
    assert_eq!(
        final_registry.accounts[0].tokens,
        relogged.accounts[0].tokens
    );
    assert_eq!(final_registry.accounts[0].last_primary_percentage, 12.0);
}

#[test]
fn status_does_not_attribute_cli_quota_without_verified_auth_file() {
    let accounts = depleted_accounts(true);
    let active = &accounts.accounts[0];
    let status = DaemonStatusFileBuilder::build(&accounts, Some(active), &active.id, None);

    assert!(status.active_account_id.is_none());
    assert!(status.accounts.iter().all(|account| !account.is_active));
}

#[test]
fn cli_status_file_identity_requires_matching_live_auth_tokens() {
    let env = TestEnv::new("cli_status_identity");
    let account = TestAccountSpec {
        id: "active",
        email: "active@example.com",
        plan: "plus",
        sprint_pct: 45.0,
        ..TestAccountSpec::default()
    }
    .build();
    env.populate(vec![account.clone()], Some("active"), None);
    let binding = CliAuthFileIdentityService::verified_id(&account);
    assert!(binding.is_some());
    let status = DaemonStatusFileBuilder::build(
        &depleted_accounts(true),
        Some(&account),
        &account.id,
        binding,
    );
    assert_eq!(status.active_account_id.as_deref(), Some("active"));

    let mut auth = read_active_auth_json().unwrap();
    auth.tokens.as_mut().unwrap().access_token = "different-test-token".into();
    write_active_auth_json(&auth).unwrap();
    assert!(CliAuthFileIdentityService::verified_id(&account).is_none());
}

#[test]
fn loop_audit_line_is_written_on_change_and_one_shot_always() {
    let home = TestCodexHome::new("daemon-audit-dedupe");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    let mut account = depleted_accounts(true).accounts.remove(0);
    let mut audit = crate::distribution::daemon_audit_log::DaemonAuditLog::default();
    let start = std::time::Instant::now();
    let audit_lines = || {
        std::fs::read_to_string(crate::logger::switcher_log_path())
            .unwrap_or_default()
            .lines()
            .filter(|line| line.contains("[AUDIT] Active sprint="))
            .count()
    };
    for step in 0..20 {
        super::log_active_audit(
            &account,
            Some(&mut audit),
            start + std::time::Duration::from_secs(step * 3),
        );
    }
    assert_eq!(audit_lines(), 1);
    account.last_primary_percentage = 12.5;
    super::log_active_audit(
        &account,
        Some(&mut audit),
        start + std::time::Duration::from_secs(61),
    );
    assert_eq!(audit_lines(), 2);
    // Quota fields precede the unquoted account_ref, so redaction keeps them.
    let log = std::fs::read_to_string(crate::logger::switcher_log_path()).unwrap();
    assert!(log.contains("[AUDIT] Active sprint=12.5% weekly="), "{log}");
    for (step, change) in [
        |account: &mut crate::models::AccountConfig| account.last_weekly_percentage = Some(1.0),
        |account: &mut crate::models::AccountConfig| account.last_credits = Some(9),
        |account: &mut crate::models::AccountConfig| account.id = "other".into(),
    ]
    .into_iter()
    .enumerate()
    {
        change(&mut account);
        super::log_active_audit(
            &account,
            Some(&mut audit),
            start + std::time::Duration::from_secs(62 + step as u64),
        );
        assert_eq!(audit_lines(), 3 + step, "change {step} must be audited");
    }
    super::log_active_audit(&account, None, start);
    super::log_active_audit(&account, None, start);
    assert_eq!(audit_lines(), 7);
}

#[test]
fn audit_line_reports_window_percent_and_multiplier_not_capacity() {
    let home = TestCodexHome::new("daemon-audit-capacity");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    let mut pro = depleted_accounts(true).accounts.remove(0);
    pro.plan_multiplier = Some(20.0);
    pro.last_primary_percentage = 2000.0;
    pro.last_weekly_percentage = Some(1000.0);
    pro.last_credits = Some(0);
    super::log_active_audit(&pro, None, std::time::Instant::now());
    let mut free = pro.clone();
    free.plan_multiplier = None;
    free.plan_type = "free".into();
    free.last_primary_percentage = 10.0;
    free.last_weekly_percentage = None;
    super::log_active_audit(&free, None, std::time::Instant::now());

    let log = std::fs::read_to_string(crate::logger::switcher_log_path()).unwrap();
    assert!(
        log.contains(
            "[AUDIT] Active sprint=100.0% weekly=50.0% multiplier=20 credits=0 account_ref="
        ),
        "{log}"
    );
    assert!(
        log.contains(
            "[AUDIT] Active sprint=50.0% weekly=100.0% multiplier=0.2 credits=0 account_ref="
        ),
        "{log}"
    );
}

#[test]
fn audit_line_falls_back_to_the_plan_multiplier_and_logs_multiplier_changes() {
    let home = TestCodexHome::new("daemon-audit-multiplier");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    let mut pro = depleted_accounts(true).accounts.remove(0);
    pro.plan_type = "pro".into();
    pro.plan_multiplier = Some(0.0);
    pro.last_primary_percentage = 1000.0;
    pro.last_weekly_percentage = None;
    pro.last_credits = Some(2);
    let mut audit = crate::distribution::daemon_audit_log::DaemonAuditLog::default();
    let start = std::time::Instant::now();
    super::log_active_audit(&pro, Some(&mut audit), start);
    // Same percentages under a new multiplier are a new line, not a repeat.
    pro.plan_multiplier = Some(10.0);
    pro.last_primary_percentage = 500.0;
    super::log_active_audit(
        &pro,
        Some(&mut audit),
        start + std::time::Duration::from_secs(3),
    );

    let log = std::fs::read_to_string(crate::logger::switcher_log_path()).unwrap();
    let lines: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("[AUDIT]"))
        .collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(
        lines[0].contains("sprint=50.0% weekly=100.0% multiplier=20 credits=2"),
        "{log}"
    );
    assert!(
        lines[1].contains("sprint=50.0% weekly=100.0% multiplier=10 credits=2"),
        "{log}"
    );
}
