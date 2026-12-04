use super::DistributionPlan;
use crate::distribution::distribution_candidate::DistributionCandidate;
use crate::distribution::LogRedactionService;

fn plan() -> DistributionPlan {
    let label = LogRedactionService::sanitize_field("account_id", "synthetic-b");
    let mut skipped = DistributionCandidate::eligible(
        "synthetic-c".into(),
        LogRedactionService::sanitize_field("account_id", "synthetic-c"),
        "plus".into(),
        false,
        0.0,
        None,
        0,
        None,
        0,
    );
    skipped.eligible = false;
    skipped.skip_reason = Some("no_quota".into());
    DistributionPlan {
        current_app_id: Some("synthetic-a".into()),
        current_cli_id: Some("synthetic-a".into()),
        target_app_id: Some("synthetic-b".into()),
        target_cli_id: None,
        app_switch_needed: true,
        cli_switch_needed: false,
        restart_required: true,
        decision_reason: "quota".into(),
        evaluated_candidates: vec![
            DistributionCandidate::eligible(
                "synthetic-b".into(),
                label,
                "team".into(),
                true,
                40.0,
                Some(60.0),
                1,
                None,
                1,
            ),
            skipped,
        ],
    }
}

/// `DistributionAuditLogger::log_event` writes the detail through
/// `sanitize_text`; every field must survive it unchanged.
#[test]
fn decision_detail_survives_redaction_with_every_field() {
    let detail = plan().decision_log_detail();
    let b = LogRedactionService::sanitize_field("account_id", "synthetic-b");
    let c = LogRedactionService::sanitize_field("account_id", "synthetic-c");
    let expected = format!(
        "app_ref={b} cli_ref=none restart_required=true candidates=[{b}:eligible, {c}:skip(no_quota)]"
    );
    assert_eq!(detail, expected);
    assert_eq!(LogRedactionService::sanitize_text(&detail), expected);
    assert!(!expected.contains("synthetic-"));
}

#[test]
fn dry_run_message_survives_redaction_with_both_references() {
    let message = plan().dry_run_log_message();
    let b = LogRedactionService::sanitize_field("account_id", "synthetic-b");
    let expected = format!("Dry run completed: app_ref={b}, cli_ref=none");
    assert_eq!(message, expected);
    assert_eq!(LogRedactionService::sanitize_text(&message), expected);
}

/// The old keys were sensitive: their unquoted value hid the rest of the line.
#[test]
fn the_previous_target_keys_lost_every_later_field() {
    let b = LogRedactionService::sanitize_field("account_id", "synthetic-b");
    let old = LogRedactionService::sanitize_text(&format!(
        "app_target={b} cli_target=none restart_required=true candidates=[]"
    ));
    assert!(!old.contains("restart_required"), "{old}");
}
