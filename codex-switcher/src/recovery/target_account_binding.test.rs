use super::validate_target_account_binding;
use crate::recovery::pending_target::PendingTarget;

const ID: &str = "01a098c2-0fae-74d2-a80c-45d89e910e79";

fn deferred_to(owner: &str) -> Vec<PendingTarget> {
    vec![PendingTarget {
        id: ID.into(),
        offset: Some(42),
        awaiting_owner: true,
        captured_restart: true,
        owner_account_id: Some(owner.into()),
        auth_rotation: None,
    }]
}

#[test]
fn a_refused_deferred_target_names_which_binding_failed_without_an_account() {
    let targets = deferred_to("owner-account");
    let unverified = validate_target_account_binding(&targets, &[ID.into()], None).unwrap_err();
    assert!(
        unverified.ends_with("(binding=desktop_account_unverified)"),
        "{unverified}"
    );
    let differs =
        validate_target_account_binding(&targets, &[ID.into()], Some("other-account")).unwrap_err();
    assert!(
        differs.ends_with("(binding=owner_account_differs)"),
        "{differs}"
    );
    for message in [&unverified, &differs] {
        assert!(!message.contains("owner-account") && !message.contains("other-account"));
    }
    assert!(validate_target_account_binding(&targets, &[ID.into()], Some("owner-account")).is_ok());
}

#[test]
fn the_refusal_survives_log_redaction_before_the_task_reference() {
    let targets = deferred_to("owner-account");
    let reason = validate_target_account_binding(&targets, &[ID.into()], None).unwrap_err();
    let line = crate::recovery::recovery_log_line::RecoveryLogLine::failed(ID, &reason);
    let sanitized = crate::distribution::LogRedactionService::sanitize_text(&line);
    assert!(
        sanitized.contains("binding=desktop_account_unverified"),
        "{sanitized}"
    );
}
