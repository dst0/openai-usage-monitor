use super::{
    DaemonTickFailureReporter, TICK_FAILURES_BEFORE_WATCHDOG_HOLD, TICK_FAILURE_SUMMARY_INTERVAL,
};
use std::time::{Duration, Instant};

const SYNC: &str = "Active Desktop credentials could not be uniquely synchronized";
const OPEN: &str = "Active credential file could not be opened safely";

#[test]
fn first_failure_logs_its_cause_and_repeats_are_collapsed() {
    let mut reporter = DaemonTickFailureReporter::default();
    let start = Instant::now();
    assert_eq!(
        reporter.observe(Some(SYNC), start),
        vec![format!("Daemon tick failed: {SYNC}")]
    );
    assert!(!reporter.holds_watchdog());
    // The live cadence: ~1,000 identical failures per hour.
    let mut lines = Vec::new();
    for second in (4..3600).step_by(4) {
        lines.extend(reporter.observe(Some(SYNC), start + Duration::from_secs(second)));
    }
    assert!(reporter.holds_watchdog());
    let summaries = 3600 / TICK_FAILURE_SUMMARY_INTERVAL.as_secs() as usize;
    assert!(
        lines.len() <= summaries,
        "{} lines for one repeated cause",
        lines.len()
    );
    assert!(lines[0].starts_with(&format!("Daemon tick still failing: {SYNC} (consecutive=")));
    assert!(lines[0].contains("unlogged_repeats=150)"), "{}", lines[0]);
}

#[test]
fn a_changed_cause_closes_the_old_streak_and_logs_the_new_one() {
    let mut reporter = DaemonTickFailureReporter::default();
    let start = Instant::now();
    reporter.observe(Some(SYNC), start);
    reporter.observe(Some(SYNC), start + Duration::from_secs(3));
    reporter.observe(Some(SYNC), start + Duration::from_secs(6));
    let lines = reporter.observe(Some(OPEN), start + Duration::from_secs(9));
    assert_eq!(
        lines,
        vec![
            format!("Daemon tick failure changed after consecutive=3 failures (unlogged_repeats=2): {SYNC}"),
            format!("Daemon tick failed: {OPEN}"),
        ]
    );
    assert!(
        !reporter.holds_watchdog(),
        "a new cause starts a new streak"
    );
}

#[test]
fn success_reports_recovery_and_releases_the_watchdog() {
    let mut reporter = DaemonTickFailureReporter::default();
    let start = Instant::now();
    assert!(
        reporter.observe(None, start).is_empty(),
        "no streak, no line"
    );
    for step in 0..TICK_FAILURES_BEFORE_WATCHDOG_HOLD {
        reporter.observe(Some(OPEN), start + Duration::from_secs(u64::from(step)));
    }
    assert!(reporter.holds_watchdog());
    assert_eq!(
        reporter.observe(None, start + Duration::from_secs(9)),
        vec![format!(
            "Daemon tick recovered after consecutive=2 failures (unlogged_repeats=1): {OPEN}"
        )]
    );
    assert!(!reporter.holds_watchdog());
    assert_eq!(
        reporter.observe(Some(OPEN), start + Duration::from_secs(10)),
        vec![format!("Daemon tick failed: {OPEN}")],
        "after recovery the same cause is news again"
    );
}

#[test]
fn causes_are_sanitized_before_logging_and_comparison() {
    let mut reporter = DaemonTickFailureReporter::default();
    let start = Instant::now();
    let lines = reporter.observe(Some("upstream said Bearer secret-token-value"), start);
    assert_eq!(lines.len(), 1);
    assert!(!lines[0].contains("secret-token-value"), "{}", lines[0]);
    assert!(
        reporter
            .observe(
                Some("upstream said Bearer other-token-value"),
                start + Duration::from_secs(3)
            )
            .is_empty(),
        "two secrets redact to one cause"
    );
    assert!(reporter.holds_watchdog());
}

#[test]
fn a_changed_binding_reason_is_a_changed_cause_and_survives_redaction() {
    let rotated = format!("{SYNC} (reason=rotated_token_without_identity_proof)");
    let api_key = format!("{SYNC} (reason=auth_mode_not_chatgpt)");
    let mut reporter = DaemonTickFailureReporter::default();
    let start = Instant::now();
    assert_eq!(
        reporter.observe(Some(&rotated), start),
        vec![format!("Daemon tick failed: {rotated}")]
    );
    reporter.observe(Some(&rotated), start + Duration::from_secs(3));
    assert!(reporter.holds_watchdog());
    let lines = reporter.observe(Some(&api_key), start + Duration::from_secs(6));
    assert_eq!(
        lines,
        vec![
            format!("Daemon tick failure changed after consecutive=2 failures (unlogged_repeats=1): {rotated}"),
            format!("Daemon tick failed: {api_key}"),
        ]
    );
    // A new reason starts a new streak, so the watchdog hold restarts.
    assert!(!reporter.holds_watchdog());
}
