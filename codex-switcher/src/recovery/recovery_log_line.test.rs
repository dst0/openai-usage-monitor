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
    assert!(!skipped.contains("fc16-7502"), "{skipped}");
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

/// Every log format string in the crate keeps reasons and error text ahead of
/// an identifier field; a call site that writes `thread={..} reason=` would
/// lose its reason to redaction whenever the identifier is not a UUID.
#[test]
fn no_log_format_puts_a_reason_after_an_identifier() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![root];
    let mut offenders = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with(".test.rs") {
                continue;
            }
            for (index, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
                for key in [
                    "thread=",
                    "thread_id=",
                    "turn=",
                    "account_ref=",
                    "operation_id=",
                ] {
                    let Some(at) = line.find(key) else { continue };
                    let rest = &line[at + key.len()..];
                    if !rest.starts_with('{') {
                        continue;
                    }
                    if ["reason=", "error=", "cause="]
                        .iter()
                        .any(|field| rest.contains(field))
                    {
                        offenders.push(format!("{}:{}", path.display(), index + 1));
                    }
                }
            }
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
}
