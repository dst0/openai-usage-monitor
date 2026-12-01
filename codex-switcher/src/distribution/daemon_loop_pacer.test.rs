use super::DaemonLoopPacer;
use crate::distribution::daemon_tick_context::DaemonTickContext;
use crate::distribution::daemon_tick_report::DaemonTickReport;
use crate::models::{AccountsFile, Settings};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

const UNIX_START: i64 = 1_800_000_000;

fn registry(auto_switch: bool) -> AccountsFile {
    let account = |id: &str, primary: f64| {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "email": format!("{id}@example.invalid"),
            "account_id": format!("{id}-workspace"),
            "tokens": {"access_token": "synthetic-access"},
            "last_primary_percentage": primary,
            "last_weekly_percentage": 50.0,
            "last_credits": 1,
        }))
        .unwrap()
    };
    AccountsFile {
        active_account_id: Some("active".into()),
        settings: Settings {
            auto_switch_enabled: auto_switch,
            auto_reset_weekly_enabled: true,
            ..Settings::default()
        },
        accounts: vec![account("active", 0.0), account("reserve", 100.0)],
    }
}

/// One loop cycle: the tick refreshes the active account (unless
/// `throttled`) and writes its own `last_checked`.
fn cycle(
    pacer: &mut DaemonLoopPacer,
    context: &mut DaemonTickContext,
    start: Instant,
    result: Result<DaemonTickReport, String>,
    throttled: bool,
) -> (AccountsFile, Vec<String>) {
    pacer.tick_started(start, UNIX_START);
    if !throttled {
        assert!(context.quota_throttle.admit("active", start));
    }
    let mut after = registry(true);
    after.accounts[0].last_checked = Some("written by this tick".into());
    let lines = pacer.tick_finished(context, &result, start, Some(&after), start);
    (after, lines)
}

fn ok(retry_requested: bool) -> Result<DaemonTickReport, String> {
    Ok(DaemonTickReport { retry_requested })
}

#[test]
fn the_ticks_own_registry_write_does_not_wake_but_retry_does() {
    let start = Instant::now();
    let mut context = DaemonTickContext::default();
    let mut pacer = DaemonLoopPacer::new(start, UNIX_START);
    let (after, _) = cycle(&mut pacer, &mut context, start, ok(false), false);
    let later = start + Duration::from_secs(60);
    assert_eq!(
        pacer.wake_reason(&context, later, || Some(after.clone()), |_| false),
        None
    );
    let (after, _) = cycle(&mut pacer, &mut context, start, ok(true), true);
    assert!(pacer
        .wake_reason(&context, later, || Some(after), |_| false)
        .is_some());
}

#[test]
fn an_armed_distribution_backoff_reaches_the_watchdog() {
    let start = Instant::now();
    let mut context = DaemonTickContext::default();
    let mut pacer = DaemonLoopPacer::new(start, UNIX_START);
    let (after, _) = cycle(&mut pacer, &mut context, start, ok(true), false);
    for _ in 0..2 {
        context
            .backoff
            .record_pre_signal_failure("plan", "WINDOW_ACCESS_FAILED", "denied", start);
    }
    let later = start + Duration::from_secs(60);
    assert_eq!(
        pacer.wake_reason(&context, later, || Some(after), |_| false),
        None
    );
}

#[test]
fn a_repeating_failure_holds_the_depleted_wake_but_not_a_new_blocked_task() {
    let start = Instant::now();
    let mut context = DaemonTickContext::default();
    let mut pacer = DaemonLoopPacer::new(start, UNIX_START);
    let failure = || {
        Err::<DaemonTickReport, _>("Active credential file could not be opened safely".to_string())
    };
    let (_, first) = cycle(&mut pacer, &mut context, start, failure(), false);
    assert_eq!(first.len(), 1);
    let later = start + Duration::from_secs(60);
    let (after, second) = cycle(&mut pacer, &mut context, later, failure(), false);
    assert!(second.is_empty(), "the repeat is collapsed");
    let mut changed = after;
    changed.accounts[1].last_checked = Some("another writer".into());
    let probe_time = later + Duration::from_secs(30);
    assert_eq!(
        pacer.wake_reason(&context, probe_time, || Some(changed.clone()), |_| false),
        None
    );
    assert_eq!(
        pacer.wake_reason(&context, probe_time, || Some(changed), |_| true),
        Some("task blocked by quota since the last tick")
    );
}

#[test]
fn registry_and_probe_are_untouched_inside_the_floor_or_when_unreadable() {
    let start = Instant::now();
    let mut context = DaemonTickContext::default();
    let mut pacer = DaemonLoopPacer::new(start, UNIX_START);
    cycle(&mut pacer, &mut context, start, ok(true), false);
    let loads = Cell::new(0);
    let probes = Cell::new(0);
    let load = || {
        loads.set(loads.get() + 1);
        None
    };
    let probe = |_| {
        probes.set(probes.get() + 1);
        true
    };
    assert_eq!(
        pacer.wake_reason(&context, start + Duration::from_secs(29), load, probe),
        None
    );
    assert_eq!((loads.get(), probes.get()), (0, 0));
    assert_eq!(
        pacer.wake_reason(&context, start + Duration::from_secs(30), load, probe),
        None
    );
    assert_eq!((loads.get(), probes.get()), (1, 0));
}

#[test]
fn only_a_tick_that_refreshed_the_active_account_moves_the_probe_window() {
    let start = Instant::now();
    let mut context = DaemonTickContext::default();
    let mut pacer = DaemonLoopPacer::new(start, UNIX_START - 100);
    let (after, _) = cycle(&mut pacer, &mut context, start, ok(false), true);
    let seen = RefCell::new(Vec::new());
    let later = start + Duration::from_secs(30);
    let _ = pacer.wake_reason(
        &context,
        later,
        || Some(after.clone()),
        |since| {
            seen.borrow_mut().push(since);
            false
        },
    );
    cycle(&mut pacer, &mut context, start, ok(false), false);
    let _ = pacer.wake_reason(
        &context,
        later,
        || Some(after),
        |since| {
            seen.borrow_mut().push(since);
            false
        },
    );
    assert_eq!(*seen.borrow(), vec![UNIX_START - 100, UNIX_START]);
}
