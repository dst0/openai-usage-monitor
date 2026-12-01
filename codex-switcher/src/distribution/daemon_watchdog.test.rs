use super::{registry_fingerprint, DaemonWatchdog, MIN_WATCHDOG_TICK_INTERVAL};
use crate::models::{AccountConfig, AccountsFile, Settings};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

const UNIX_START: i64 = 1_800_000_000;

fn account(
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
fn live_storm_registry() -> AccountsFile {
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

fn switching_registry() -> AccountsFile {
    let mut registry = live_storm_registry();
    registry.settings.auto_switch_enabled = true;
    registry.settings.auto_reset_weekly_enabled = false;
    registry
}

fn after_tick(registry: &AccountsFile, start: Instant, retry: bool) -> DaemonWatchdog {
    let mut watchdog = DaemonWatchdog::new(start, UNIX_START);
    watchdog.tick_started(start, UNIX_START);
    watchdog.tick_finished(Some(registry), retry);
    watchdog
}

fn at(start: Instant, seconds: u64) -> (Instant, i64) {
    (
        start + Duration::from_secs(seconds),
        UNIX_START + seconds as i64,
    )
}

/// Replays the daemon loop for `hours`: a full tick takes one second, then
/// the watchdog is asked every two seconds until the 180 s poll interval
/// ends or it wakes. Returns the number of full ticks and of watchdog wakes.
fn simulate_ticks(
    registry: &AccountsFile,
    hours: u64,
    retry_requested: bool,
    blocked: impl Fn(i64, i64) -> bool,
) -> (u32, u32) {
    let start = Instant::now();
    let mut watchdog = DaemonWatchdog::new(start, UNIX_START);
    let mut seconds = 0_u64;
    let mut ticks = 0;
    let mut wakes = 0;
    while seconds < hours * 3600 {
        let (now, unix) = at(start, seconds);
        watchdog.tick_started(now, unix);
        ticks += 1;
        seconds += 1;
        watchdog.tick_finished(Some(registry), retry_requested);
        let sleep_start = seconds;
        while seconds - sleep_start < 180 {
            seconds += 2;
            let (now, unix) = at(start, seconds);
            if watchdog
                .wake_reason(registry, false, false, now, unix, |window| {
                    blocked(unix, window)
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
    // One task hits its quota during the run. The probe only reports quota
    // errors newer than the last tick's start, in whole seconds; an error in
    // the very second a tick started is reported once more, 30 s later,
    // rather than risk missing one the tick's own probe did not yet see.
    for offset in [1_000, 1_001] {
        let blocked_at = UNIX_START + offset;
        let (_, wakes) = simulate_ticks(&live_storm_registry(), 1, false, |now, window| {
            (now - window..=now).contains(&blocked_at)
        });
        assert!((1..=2).contains(&wakes), "offset={offset} wakes={wakes}");
    }
}

#[test]
fn worst_case_retry_wake_is_bounded_by_the_minimum_interval() {
    // Every check would wake, so the floor alone sets the pace: a 1 s tick
    // and 2 s checks make the cycle 31 s.
    let (ticks, _) = simulate_ticks(&switching_registry(), 1, true, |_, _| true);
    let bound = 3600 / MIN_WATCHDOG_TICK_INTERVAL.as_secs() as u32;
    assert!(ticks <= bound, "ticks={ticks} bound={bound}");
    assert!(
        ticks >= 3600 / 32,
        "retry should still run near the floor: {ticks}"
    );
}

#[test]
fn depleted_switching_wakes_only_for_an_unseen_registry_change() {
    let start = Instant::now();
    let registry = switching_registry();
    let watchdog = after_tick(&registry, start, false);
    let (now, unix) = at(start, 120);
    assert_eq!(
        watchdog.wake_reason(&registry, false, false, now, unix, |_| false),
        None,
        "the tick already acted on this registry"
    );

    // Another process (the codex wrapper, `cxi status`) refreshed quota.
    let mut changed = registry.clone();
    changed.accounts[1].last_checked = Some("2026-12-02T00:00:00Z".into());
    let (early, early_unix) = at(start, 29);
    assert_eq!(
        watchdog.wake_reason(&changed, false, false, early, early_unix, |_| false),
        None,
        "never sooner than the minimum interval"
    );
    assert!(watchdog
        .wake_reason(&changed, false, false, now, unix, |_| false)
        .is_some());

    // A registry that is not depleted never wakes on its own.
    let mut healthy = changed;
    healthy.accounts[0].last_primary_percentage = 50.0;
    assert_eq!(
        watchdog.wake_reason(&healthy, false, false, now, unix, |_| false),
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
    let (now, unix) = at(start, 60);
    let probes = Cell::new(0);
    assert_eq!(
        watchdog.wake_reason(&changed, false, false, now, unix, |_| {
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
        watchdog.wake_reason(&switching, true, false, now, unix, |_| false),
        None,
        "an automatic-distribution hold suppresses the depleted wake"
    );
    assert!(watchdog
        .wake_reason(&switching, false, false, now, unix, |_| false)
        .is_some());
}

#[test]
fn held_distribution_keeps_the_weekly_blocked_task_wake() {
    let start = Instant::now();
    let mut registry = switching_registry();
    registry.settings.auto_reset_weekly_enabled = true;
    let watchdog = after_tick(&registry, start, false);
    let (now, unix) = at(start, 31);
    assert!(watchdog
        .wake_reason(&registry, true, false, now, unix, |_| true)
        .is_some());
    registry.settings.auto_reset_weekly_enabled = false;
    let probes = Cell::new(0);
    assert_eq!(
        watchdog.wake_reason(&registry, true, false, now, unix, |_| {
            probes.set(probes.get() + 1);
            true
        }),
        None
    );
    assert_eq!(probes.get(), 0, "nothing can act, so no SQLite probe");
}

#[test]
fn persistent_tick_failure_and_floor_skip_every_probe() {
    let start = Instant::now();
    let mut registry = switching_registry();
    registry.settings.auto_reset_weekly_enabled = true;
    let watchdog = after_tick(&registry, start, true);
    let probes = Cell::new(0);
    let probe = |_| {
        probes.set(probes.get() + 1);
        true
    };
    let (now, unix) = at(start, 600);
    assert_eq!(
        watchdog.wake_reason(&registry, false, true, now, unix, probe),
        None
    );
    let (early, early_unix) = at(start, 28);
    assert!(!watchdog.floor_elapsed(early));
    assert_eq!(
        watchdog.wake_reason(&registry, false, false, early, early_unix, probe),
        None
    );
    assert_eq!(probes.get(), 0);
}

#[test]
fn blocked_task_probe_window_starts_at_the_last_tick() {
    let start = Instant::now();
    let registry = live_storm_registry();
    let mut watchdog = after_tick(&registry, start, false);
    let windows = RefCell::new(Vec::new());
    let (now, unix) = at(start, 45);
    let reason = watchdog.wake_reason(&registry, false, false, now, unix, |window| {
        windows.borrow_mut().push(window);
        true
    });
    assert_eq!(reason, Some("task blocked by quota since the last tick"));
    // A wall clock that steps back never yields an empty or negative window.
    watchdog.tick_started(start, unix + 500);
    let _ = watchdog.wake_reason(&registry, false, false, now, unix, |window| {
        windows.borrow_mut().push(window);
        false
    });
    assert_eq!(*windows.borrow(), vec![45, 1]);
}

#[test]
fn missing_active_pointer_uses_the_first_account_like_the_tick() {
    let start = Instant::now();
    let registry = switching_registry();
    let watchdog = after_tick(&registry, start, true);
    let mut unpointed = registry;
    unpointed.active_account_id = None;
    let (now, unix) = at(start, 30);
    assert!(watchdog
        .wake_reason(&unpointed, false, false, now, unix, |_| false)
        .is_some());
    unpointed.accounts.swap(0, 1);
    assert_eq!(
        watchdog.wake_reason(&unpointed, false, false, now, unix, |_| false),
        None
    );
}

#[test]
fn unreadable_registry_after_a_tick_counts_as_changed() {
    let start = Instant::now();
    let registry = switching_registry();
    let mut watchdog = DaemonWatchdog::new(start, UNIX_START);
    watchdog.tick_finished(None, false);
    let (now, unix) = at(start, 30);
    assert!(watchdog
        .wake_reason(&registry, false, false, now, unix, |_| false)
        .is_some());
}

#[test]
fn fingerprint_tracks_every_switch_input() {
    let base = switching_registry();
    let same = base.clone();
    assert_eq!(registry_fingerprint(&base), registry_fingerprint(&same));
    let mutations: Vec<fn(&mut AccountsFile)> = vec![
        |r| r.active_account_id = Some("reserve".into()),
        |r| r.settings.auto_switch_enabled = false,
        |r| r.settings.auto_switch_business_only = true,
        |r| r.settings.auto_switch_business_priority = !r.settings.auto_switch_business_priority,
        |r| r.settings.auto_reset_weekly_enabled = true,
        |r| r.settings.switch_threshold_percent = 5.0,
        |r| r.accounts[1].enabled = false,
        |r| r.accounts[1].last_primary_percentage = 99.0,
        |r| r.accounts[1].last_weekly_percentage = None,
        |r| r.accounts[1].last_credits = Some(0),
        |r| r.accounts[1].last_error = Some("status code 429".into()),
        |r| r.accounts[1].last_checked = Some("later".into()),
        |r| r.accounts[1].plan_multiplier = Some(5.0),
        |r| r.accounts[1].tokens.access_token = String::new(),
        |r| r.accounts.pop().map(|_| ()).unwrap_or(()),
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
