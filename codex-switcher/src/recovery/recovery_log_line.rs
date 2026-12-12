/// Recovery outcome lines that carry a reason. The reason comes first: the
/// redactor ends an unquoted `thread=` value at whitespace only when it is a
/// UUID, and otherwise hides it and the rest of the line. A failure is the
/// likeliest place for a malformed task ID, so a trailing reason would be
/// lost exactly when it is needed.
pub struct RecoveryLogLine;

impl RecoveryLogLine {
    /// Writes `failed` to stderr, redacted when the process runs in the
    /// background.
    pub fn report_failed(thread: &str, reason: &str) {
        crate::runtime_error!("{}", Self::failed(thread, reason));
    }

    pub fn report_skipped_completed(thread: &str) {
        crate::runtime_print!("{}", Self::skipped_completed(thread));
    }

    pub fn failed(thread: &str, reason: &str) -> String {
        format!("RECOVERY_FAILED reason={reason} thread={thread}")
    }

    pub fn skipped_completed(thread: &str) -> String {
        format!("RECOVERY_SKIPPED reason=completed thread={thread}")
    }

    pub fn deferred_unverified(thread: &str, reason: &str) -> String {
        format!("DEFERRED_RECOVERY_UNVERIFIED reason={reason} thread={thread}")
    }

    pub fn deferred_target_claimed(thread: &str, account_verified: bool) -> String {
        format!(
            "RECOVERY_DEFERRED_TARGET_CLAIMED reason=explicit_request \
             account_verified={account_verified} thread={thread}"
        )
    }
}

#[cfg(test)]
#[path = "recovery_log_line.test.rs"]
mod tests;
