use super::AccountSwitchLogLine;
use crate::distribution::LogRedactionService;

const ACCOUNT: &str = "synthetic-account-0001";
const EMAIL: &str = "synthetic.owner@example.invalid";

/// The logger writes every message through `sanitize_text`; these tests use
/// that exact path, so a field that only survives `format!` does not count.
fn logged(line: &str) -> String {
    LogRedactionService::sanitize_text(line)
}

fn account_ref() -> String {
    LogRedactionService::sanitize_field("account_id", ACCOUNT)
}

fn email_ref() -> String {
    LogRedactionService::sanitize_field("email", EMAIL)
}

#[test]
fn starting_line_keeps_every_reference_and_the_thread_count() {
    let line = logged(&AccountSwitchLogLine::starting(
        "synthetic-previous",
        ACCOUNT,
        EMAIL,
        3,
    ));
    let previous = LogRedactionService::sanitize_field("account_id", "synthetic-previous");
    assert_eq!(
        line,
        format!(
            "Starting account switch previous_ref={previous} target_ref={} target_email_ref={} [running_threads=3]",
            account_ref(),
            email_ref()
        )
    );
}

#[test]
fn recovery_failure_line_keeps_the_error_and_both_references() {
    let error = "Desktop IPC owner discovery timed out after 90 s";
    let line = logged(&AccountSwitchLogLine::recovery_failed(
        ACCOUNT, EMAIL, error,
    ));
    assert!(line.contains(error), "{line}");
    assert!(
        line.contains(&format!("account_ref={}", account_ref())),
        "{line}"
    );
    assert!(
        line.contains(&format!("email_ref={}", email_ref())),
        "{line}"
    );
    assert!(!line.contains(ACCOUNT) && !line.contains(EMAIL), "{line}");
}

#[test]
fn success_line_keeps_the_recovery_outcome_and_both_references() {
    for (recovery, expected) in [
        (None, "[recovery_error=None]".to_string()),
        (
            Some("recovery target awaits an owner".to_string()),
            "[recovery_error=Some(\"recovery target awaits an owner\")]".to_string(),
        ),
    ] {
        let line = logged(&AccountSwitchLogLine::switched(ACCOUNT, EMAIL, &recovery));
        assert!(line.contains(&expected), "{line}");
        assert!(
            line.contains(&format!("account_ref={}", account_ref())),
            "{line}"
        );
        assert!(
            line.contains(&format!("email_ref={}", email_ref())),
            "{line}"
        );
    }
}

/// The error text is arbitrary. Moving the reference fields after it must not
/// let a secret inside it escape: the redactor still hides an unquoted
/// sensitive value and everything after it, the references included.
#[test]
fn a_secret_inside_the_recovery_error_stays_hidden() {
    let error = "refresh failed password=synthetic pass phrase";
    let line = logged(&AccountSwitchLogLine::recovery_failed(
        ACCOUNT, EMAIL, error,
    ));
    assert!(
        !line.contains("synthetic pass") && !line.contains("phrase"),
        "{line}"
    );
    assert!(line.contains("refresh failed password=[TOKEN]"), "{line}");
    let line = logged(&AccountSwitchLogLine::switched(
        ACCOUNT,
        EMAIL,
        &Some(error.to_string()),
    ));
    assert!(
        !line.contains("synthetic pass") && !line.contains("phrase"),
        "{line}"
    );
    assert!(!line.contains(ACCOUNT) && !line.contains(EMAIL), "{line}");
}
