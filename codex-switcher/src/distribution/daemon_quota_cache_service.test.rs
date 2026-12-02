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

#[test]
fn refresh_reports_refreshed_accounts_and_prunes_removed_ones() {
    let mut registry = accounts();
    let mut throttle = QuotaRefreshThrottle::default();
    let start = Instant::now();
    let refreshed =
        DaemonQuotaCacheService::refresh_with(&mut registry, Some(&mut throttle), start, |_, _| {});
    assert_eq!(
        refreshed,
        ["a".to_string(), "b".to_string()].into_iter().collect()
    );
    registry.accounts.retain(|account| account.id != "b");
    DaemonQuotaCacheService::refresh_with(
        &mut registry,
        Some(&mut throttle),
        start + Duration::from_secs(1),
        |_, _| {},
    );
    assert_eq!(throttle.tracked(), 1, "the removed account is forgotten");
}

#[test]
fn throttled_accounts_neither_overwrite_nor_miss_a_newer_registry_write() {
    let home = crate::storage::test_codex_home::TestCodexHome::new("daemon-throttled-merge");
    let _ = home.path();
    let mut tick_copy = accounts();
    crate::storage::save_accounts(&tick_copy).unwrap();
    // This tick refreshed "a" only; "b" was throttled and keeps its
    // tick-start copy while another process saves a newer reading.
    tick_copy.accounts[0].last_primary_percentage = 11.0;
    let mut newer = accounts();
    newer.accounts[1].last_primary_percentage = 77.0;
    newer.accounts[1].last_checked = Some("newer".into());
    let refreshed = ["a".to_string()].into_iter().collect();
    let fresh = DaemonQuotaCacheService::persist_with_hook(&mut tick_copy, &refreshed, || {
        crate::storage::save_accounts(&newer)
    })
    .unwrap();
    let saved = crate::storage::load_accounts().unwrap();
    assert_eq!(saved.accounts[0].last_primary_percentage, 11.0);
    assert_eq!(saved.accounts[1].last_primary_percentage, 77.0);
    assert_eq!(fresh.accounts[1].last_checked.as_deref(), Some("newer"));
    // The tick goes on with the newer reading for the throttled account.
    assert_eq!(tick_copy.accounts[1].last_primary_percentage, 77.0);
    assert_eq!(tick_copy.accounts[0].last_primary_percentage, 11.0);
}
