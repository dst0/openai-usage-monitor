use super::{registry_fingerprint, DaemonWatchdog, MIN_WATCHDOG_TICK_INTERVAL};
use crate::models::{AccountConfig, AccountsFile, Settings};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

const UNIX_START: i64 = 1_800_000_000;

pub(crate) fn account(
    id: &str,
    primary: f64,
    weekly: f64,
    credits: u32,
    error: Option<&str>,
) -> AccountConfig {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "email": format!("{id}@example.invalid"),
        "account_id": format!("{id}-workspace"),
        "tokens": {"access_token": "synthetic-access"},
        "last_primary_percentage": primary,
        "last_weekly_percentage": weekly,
        "last_credits": credits,
        "last_error": error,
    }))
    .unwrap()
}

/// The live registry shape behind the 2026-11 storms: automatic switching
/// off, weekly reset on, threshold 0, and the active account depleted.
pub(crate) fn live_storm_registry() -> AccountsFile {
    AccountsFile {
        active_account_id: Some("active".into()),
        settings: Settings {
            auto_switch_enabled: false,
            auto_reset_weekly_enabled: true,
            switch_threshold_percent: 0.0,
            ..Settings::default()
        },
        accounts: vec![
            account("active", 0.0, 44.0, 3, None),
            account("reserve", 100.0, 100.0, 2, None),
        ],
    }
}

pub(crate) fn switching_registry() -> AccountsFile {
    let mut registry = live_storm_registry();
    registry.settings.auto_switch_enabled = true;
    registry.settings.auto_reset_weekly_enabled = false;
    registry
}

fn after_tick(registry: &AccountsFile, start: Instant, retry: bool) -> DaemonWatchdog {
    let mut watchdog = DaemonWatchdog::new(start, UNIX_START);
    watchdog.tick_started(start, UNIX_START);
    watchdog.tick_finished(Some(registry), retry, true);
    watchdog
}

fn at(start: Instant, seconds: u64) -> Instant {
    start + Duration::from_secs(seconds)
}

/// Replays the daemon loop for `hours`: a full tick takes one second and
/// refreshes the active account, then the watchdog is asked every two
/// seconds until the 180 s poll interval ends or it wakes. `blocked` gets the
/// current unix second and the probe's start. Returns (ticks, wakes).
fn simulate_ticks(
    registry: &AccountsFile,
    hours: u64,
    retry_requested: bool,
    blocked: impl Fn(i64, i64) -> bool,
) -> (u32, u32) {
    let start = Instant::now();
    let mut watchdog = DaemonWatchdog::new(start, UNIX_START);
    let mut seconds = 0_u64;
    let (mut ticks, mut wakes) = (0, 0);
    while seconds < hours * 3600 {
        watchdog.tick_started(at(start, seconds), UNIX_START + seconds as i64);
        ticks += 1;
        seconds += 1;
        watchdog.tick_finished(Some(registry), retry_requested, true);
        let sleep_start = seconds;
        while seconds - sleep_start < 180 {
            seconds += 2;
            let unix = UNIX_START + seconds as i64;
            if watchdog
                .wake_reason(registry, false, false, at(start, seconds), |since| {
                    blocked(unix, since)
                })
                .is_some()
            {
                wakes += 1;
                break;
            }
        }
    }
    (ticks, wakes)
}

#[test]
fn live_storm_registry_runs_only_configured_poll_ticks() {
    // Before the fix this shape woke a full tick every ~3.3 s (about 1,090
    // ticks, so ~8,700 usage requests for 8 accounts, per hour).
    let (ticks, wakes) = simulate_ticks(&live_storm_registry(), 3, false, |_, _| false);
    assert_eq!(wakes, 0);
    assert!(ticks <= 3 * 3600 / 181 + 1, "ticks={ticks}");
}

#[test]
fn weekly_reset_wakes_once_per_new_quota_blocked_task() {
    // The probe reports quota errors at or after the last refreshing tick's
    // start, in whole seconds: an error in the very second a tick started is
    // reported once more, 30 s later, rather than risk missing one that the
    // tick's own probe had not seen yet.
    for offset in [1_000, 1_001] {
        let blocked_at = UNIX_START + offset;
        let (_, wakes) = simulate_ticks(&live_storm_registry(), 1, false, |now, since| {
            (since..=now).contains(&blocked_at)
        });
        assert!((1..=2).contains(&wakes), "offset={offset} wakes={wakes}");
    }
}

#[test]
fn deferred_distribution_retries_on_the_minimum_interval_only() {
    // Retry alone (probe always false, registry unchanged) sets the pace: a
    // 1 s tick and 2 s checks make the cycle 31 s.
    let (ticks, wakes) = simulate_ticks(&switching_registry(), 1, true, |_, _| false);
    let bound = 3600 / MIN_WATCHDOG_TICK_INTERVAL.as_secs() as u32;
    assert!(ticks <= bound, "ticks={ticks} bound={bound}");
    assert!(
        ticks >= 3600 / 32,
        "retry should run near the floor: {ticks}"
    );
    assert!(
        wakes + 1 >= ticks,
        "every cycle but the last ends in a wake"
    );
    let (_, without_retry) = simulate_ticks(&switching_registry(), 1, false, |_, _| false);
    assert_eq!(without_retry, 0);
}

#[test]
fn depleted_switching_wakes_only_for_an_unseen_registry_change() {
    let start = Instant::now();
    let registry = switching_registry();
    let watchdog = after_tick(&registry, start, false);
    let now = at(start, 120);
    assert_eq!(
        watchdog.wake_reason(&registry, false, false, now, |_| false),
        None,
        "the tick already acted on this registry"
    );

    // Another process (the codex wrapper, `cxi status`) refreshed quota.
    let mut changed = registry.clone();
    changed.accounts[1].last_checked = Some("2026-12-02T00:00:00Z".into());
    assert_eq!(
        watchdog.wake_reason(&changed, false, false, at(start, 29), |_| false),
        None,
        "never sooner than the minimum interval"
    );
    assert_eq!(
        watchdog.wake_reason(&changed, false, false, at(start, 30), |_| false),
        Some("depleted active account with unseen registry change or pending retry")
    );

    // A registry that is not depleted never wakes on its own.
    let mut healthy = changed;
    healthy.accounts[0].last_primary_percentage = 50.0;
    assert_eq!(
        watchdog.wake_reason(&healthy, false, false, now, |_| false),
        None
    );
}

#[test]
fn depleted_account_wakes_nothing_when_switching_cannot_act() {
    let start = Instant::now();
    let registry = live_storm_registry();
    let mut changed = registry.clone();
    changed.accounts[1].last_checked = Some("changed".into());
    let watchdog = after_tick(&registry, start, true);
    let now = at(start, 60);
    let probes = Cell::new(0);
    assert_eq!(
        watchdog.wake_reason(&changed, false, false, now, |_| {
            probes.set(probes.get() + 1);
            false
        }),
        None,
        "auto-switch off: a depleted account alone is no reason"
    );
    assert_eq!(probes.get(), 1, "weekly reset keeps its blocked-task probe");

    let mut switching = changed.clone();
    switching.settings.auto_switch_enabled = true;
    assert_eq!(
        watchdog.wake_reason(&switching, true, false, now, |_| false),
        None,
        "an automatic-distribution hold suppresses the depleted wake"
    );
    assert_eq!(
        watchdog.wake_reason(&switching, false, true, now, |_| false),
        None,
        "a repeating tick failure suppresses the depleted wake"
    );
    assert!(watchdog
        .wake_reason(&switching, false, false, now, |_| false)
        .is_some());
}

#[test]
fn holds_keep_the_weekly_blocked_task_wake() {
    let start = Instant::now();
    let mut registry = switching_registry();
    registry.settings.auto_reset_weekly_enabled = true;
    let watchdog = after_tick(&registry, start, false);
    let now = at(start, 31);
    for (distribution_held, failure_held) in [(true, false), (false, true), (true, true)] {
        assert_eq!(
            watchdog.wake_reason(&registry, distribution_held, failure_held, now, |_| true),
            Some("task blocked by quota since the last tick")
        );
    }
    registry.settings.auto_reset_weekly_enabled = false;
    let probes = Cell::new(0);
    assert_eq!(
        watchdog.wake_reason(&registry, true, false, now, |_| {
            probes.set(probes.get() + 1);
            true
        }),
        None
    );
    assert_eq!(probes.get(), 0, "nothing can act, so no SQLite probe");
}

#[test]
fn floor_skips_every_probe() {
    let start = Instant::now();
    let mut registry = switching_registry();
    registry.settings.auto_reset_weekly_enabled = true;
    let watchdog = after_tick(&registry, start, true);
    let probes = Cell::new(0);
    let early = at(start, 29);
    assert!(!watchdog.floor_elapsed(early));
    assert!(watchdog.floor_elapsed(at(start, 30)));
    assert_eq!(
        watchdog.wake_reason(&registry, false, false, early, |_| {
            probes.set(probes.get() + 1);
            true
        }),
        None
    );
    assert_eq!(probes.get(), 0);
}

#[test]
fn probe_starts_at_the_last_tick_that_refreshed_the_active_account() {
    let start = Instant::now();
    let registry = live_storm_registry();
    let mut watchdog = after_tick(&registry, start, false);
    let seen = RefCell::new(Vec::new());
    let probe = |watchdog: &DaemonWatchdog, seconds| {
        let _ = watchdog.wake_reason(&registry, false, false, at(start, seconds), |since| {
            seen.borrow_mut().push(since);
            false
        });
    };
    probe(&watchdog, 45);
    // A throttled tick (auth-file wake) saw only cached quota: the window
    // stays where it was, so a task blocked before it is still reported.
    watchdog.tick_started(at(start, 50), UNIX_START + 50);
    watchdog.tick_finished(Some(&registry), false, false);
    probe(&watchdog, 90);
    watchdog.tick_started(at(start, 100), UNIX_START + 100);
    watchdog.tick_finished(Some(&registry), false, true);
    probe(&watchdog, 140);
    assert_eq!(
        *seen.borrow(),
        vec![UNIX_START, UNIX_START, UNIX_START + 100]
    );
}

#[test]
fn missing_active_pointer_uses_the_first_account_like_the_tick() {
    let start = Instant::now();
    let registry = switching_registry();
    let watchdog = after_tick(&registry, start, true);
    let mut unpointed = registry;
    unpointed.active_account_id = None;
    let now = at(start, 30);
    assert!(watchdog
        .wake_reason(&unpointed, false, false, now, |_| false)
        .is_some());
    unpointed.accounts.swap(0, 1);
    assert_eq!(
        watchdog.wake_reason(&unpointed, false, false, now, |_| false),
        None
    );
}

#[test]
fn unreadable_registry_after_a_tick_counts_as_changed() {
    let start = Instant::now();
    let registry = switching_registry();
    let mut watchdog = DaemonWatchdog::new(start, UNIX_START);
    watchdog.tick_finished(None, false, true);
    assert!(watchdog
        .wake_reason(&registry, false, false, at(start, 30), |_| false)
        .is_some());
}

#[test]
fn fingerprint_tracks_every_switch_input() {
    let base = switching_registry();
    let mutations: Vec<fn(&mut AccountsFile)> = vec![
        |r| r.active_account_id = Some("reserve".into()),
        |r| r.settings.auto_switch_enabled = false,
        |r| r.settings.auto_switch_business_only = true,
        |r| r.settings.auto_switch_business_priority = !r.settings.auto_switch_business_priority,
        |r| r.settings.auto_reset_weekly_enabled = true,
        |r| r.settings.switch_threshold_percent = 5.0,
        |r| r.accounts[1].enabled = false,
        |r| r.accounts[1].email = "other@example.invalid".into(),
        |r| r.accounts[1].plan_type = "plus".into(),
        |r| r.accounts[1].last_primary_percentage = 99.0,
        |r| r.accounts[1].last_weekly_percentage = None,
        |r| r.accounts[1].last_credits = Some(0),
        |r| r.accounts[1].last_error = Some("status code 429".into()),
        |r| r.accounts[1].last_checked = Some("later".into()),
        |r| r.accounts[1].plan_multiplier = Some(5.0),
        |r| r.accounts[1].tokens.access_token = String::new(),
        |r| r.accounts.truncate(1),
    ];
    for (index, mutate) in mutations.into_iter().enumerate() {
        let mut changed = base.clone();
        mutate(&mut changed);
        assert_ne!(
            registry_fingerprint(&base),
            registry_fingerprint(&changed),
            "mutation {index} must change the fingerprint"
        );
    }
}

#[test]
fn fingerprint_ignores_fields_no_decision_reads() {
    let base = switching_registry();
    let mutations: Vec<fn(&mut AccountsFile)> = vec![
        |r| r.accounts[1].name = Some("renamed".into()),
        |r| r.accounts[1].organization_name = Some("Org".into()),
        |r| r.accounts[1].tokens.access_token = "rotated-access".into(),
        |r| r.accounts[1].tokens.refresh_token = Some("rotated-refresh".into()),
        |r| r.settings.poll_interval_seconds = 60,
    ];
    for (index, mutate) in mutations.into_iter().enumerate() {
        let mut changed = base.clone();
        mutate(&mut changed);
        assert_eq!(
            registry_fingerprint(&base),
            registry_fingerprint(&changed),
            "mutation {index} must not wake the watchdog"
        );
    }
}
