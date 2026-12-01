use super::DaemonQuotaCacheService;
use crate::distribution::quota_refresh_throttle::{
    QuotaRefreshThrottle, MIN_QUOTA_REFRESH_INTERVAL,
};
use crate::distribution::test_account_spec::TestAccountSpec;
use crate::models::{AccountsFile, Settings};
use std::time::{Duration, Instant};

fn accounts() -> AccountsFile {
    let spec = |id| {
        TestAccountSpec {
            id,
            email: "synthetic@example.invalid",
            plan: "plus",
            ..TestAccountSpec::default()
        }
        .build()
    };
    let mut disabled = spec("disabled");
    disabled.enabled = false;
    AccountsFile {
        active_account_id: Some("a".into()),
        settings: Settings::default(),
        accounts: vec![spec("a"), spec("b"), disabled],
    }
}

fn refreshed(
    accounts: &mut AccountsFile,
    throttle: Option<&mut QuotaRefreshThrottle>,
    now: Instant,
) -> Vec<String> {
    let mut calls = Vec::new();
    DaemonQuotaCacheService::refresh_with(accounts, throttle, now, |account, _| {
        calls.push(account.id.clone())
    });
    calls
}

#[test]
fn loop_refreshes_each_enabled_account_at_most_once_per_interval() {
    let mut registry = accounts();
    let mut throttle = QuotaRefreshThrottle::default();
    let start = Instant::now();
    assert_eq!(
        refreshed(&mut registry, Some(&mut throttle), start),
        vec!["a", "b"]
    );
    // Watchdog, auth-file, and storm wakes 3 s apart send nothing.
    for step in 1..10 {
        assert!(refreshed(
            &mut registry,
            Some(&mut throttle),
            start + Duration::from_secs(step * 3)
        )
        .is_empty());
    }
    assert_eq!(
        refreshed(
            &mut registry,
            Some(&mut throttle),
            start + MIN_QUOTA_REFRESH_INTERVAL
        ),
        vec!["a", "b"]
    );
}

#[test]
fn one_shot_refresh_is_not_throttled_and_new_accounts_are_due() {
    let mut registry = accounts();
    let start = Instant::now();
    assert_eq!(refreshed(&mut registry, None, start), vec!["a", "b"]);
    assert_eq!(refreshed(&mut registry, None, start), vec!["a", "b"]);
    let mut throttle = QuotaRefreshThrottle::default();
    refreshed(&mut registry, Some(&mut throttle), start);
    registry.accounts.push(
        TestAccountSpec {
            id: "c",
            email: "c@example.invalid",
            plan: "plus",
            ..TestAccountSpec::default()
        }
        .build(),
    );
    assert_eq!(
        refreshed(
            &mut registry,
            Some(&mut throttle),
            start + Duration::from_secs(1)
        ),
        vec!["c"]
    );
}
