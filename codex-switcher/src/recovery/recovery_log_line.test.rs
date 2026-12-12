use super::RecoveryLogLine;
use crate::distribution::LogRedactionService;

const UUID_THREAD: &str = "019f1474-fc16-7502-b101-ec68db3e6ff7";
const MALFORMED_THREAD: &str = "019f1474-fc16-7502-b101-ec68db3e6ff7:legacy";

#[test]
fn failure_reason_survives_redaction_for_any_thread_id() {
    for thread in [UUID_THREAD, MALFORMED_THREAD] {
        let logged = LogRedactionService::sanitize_text(&RecoveryLogLine::failed(
            thread,
            "Recovery ended without verified agent work",
        ));
        assert!(
            logged.starts_with(
                "RECOVERY_FAILED reason=Recovery ended without verified agent work thread="
            ),
            "{logged}"
        );
        assert!(!logged.contains("fc16-7502"), "{logged}");

        let logged = LogRedactionService::sanitize_text(&RecoveryLogLine::deferred_unverified(
            thread,
            "Desktop owner not found",
        ));
        assert!(
            logged
                .starts_with("DEFERRED_RECOVERY_UNVERIFIED reason=Desktop owner not found thread="),
            "{logged}"
        );
        assert!(!logged.contains("fc16-7502"), "{logged}");
    }
}

#[test]
fn trailing_reason_after_a_malformed_thread_id_would_be_hidden() {
    // The pre-fix order: the reason after an unbounded thread value is lost.
    let logged = LogRedactionService::sanitize_text(&format!(
        "RECOVERY_FAILED thread={MALFORMED_THREAD} reason=Recovery ended without verified agent work"
    ));
    assert!(!logged.contains("reason="), "{logged}");
}

#[test]
fn skipped_and_claimed_lines_keep_their_fields() {
    let skipped =
        LogRedactionService::sanitize_text(&RecoveryLogLine::skipped_completed(MALFORMED_THREAD));
    assert!(
        skipped.starts_with("RECOVERY_SKIPPED reason=completed thread="),
        "{skipped}"
    );
    let claimed = LogRedactionService::sanitize_text(&RecoveryLogLine::deferred_target_claimed(
        MALFORMED_THREAD,
        true,
    ));
    assert!(
        claimed.starts_with(
            "RECOVERY_DEFERRED_TARGET_CLAIMED reason=explicit_request account_verified=true thread="
        ),
        "{claimed}"
    );
    assert!(!claimed.contains("legacy"), "{claimed}");
}
