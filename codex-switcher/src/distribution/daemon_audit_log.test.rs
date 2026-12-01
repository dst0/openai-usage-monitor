use super::{DaemonAuditLog, AUDIT_HEARTBEAT_INTERVAL};
use std::time::{Duration, Instant};

#[test]
fn unchanged_audit_is_written_once_then_hourly() {
    let mut audit = DaemonAuditLog::default();
    let start = Instant::now();
    assert!(audit.should_write("a|44.0|44.0|3".into(), start));
    let repeats = (1..1200)
        .filter(|step| {
            audit.should_write(
                "a|44.0|44.0|3".into(),
                start + Duration::from_secs(step * 3),
            )
        })
        .count();
    assert_eq!(repeats, 0, "one hour of 3 s ticks writes nothing more");
    assert!(audit.should_write("a|44.0|44.0|3".into(), start + AUDIT_HEARTBEAT_INTERVAL));
}

#[test]
fn a_change_is_written_immediately_and_restarts_the_heartbeat() {
    let mut audit = DaemonAuditLog::default();
    let start = Instant::now();
    audit.should_write("a|44.0|44.0|3".into(), start);
    assert!(audit.should_write("a|43.0|44.0|3".into(), start + Duration::from_secs(5)));
    assert!(audit.should_write("b|43.0|44.0|3".into(), start + Duration::from_secs(6)));
    assert!(!audit.should_write("b|43.0|44.0|3".into(), start + AUDIT_HEARTBEAT_INTERVAL));
    assert!(audit.should_write(
        "b|43.0|44.0|3".into(),
        start + AUDIT_HEARTBEAT_INTERVAL + Duration::from_secs(6)
    ));
}

#[test]
fn every_audited_field_counts_as_a_change() {
    let start = Instant::now();
    for changed in [
        "b|44.0|44.0|3",
        "a|43.9|44.0|3",
        "a|44.0|43.0|3",
        "a|44.0|44.0|2",
    ] {
        let mut audit = DaemonAuditLog::default();
        audit.should_write("a|44.0|44.0|3".into(), start);
        assert!(
            audit.should_write(changed.into(), start + Duration::from_secs(3)),
            "{changed}"
        );
    }
}
