use crate::distribution::LogRedactionService;

/// Builds the switch log lines that `crate::logger::log` writes through
/// `LogRedactionService::sanitize_text`. An unquoted `account_ref` value has no
/// provable end, so the redactor hides it and everything after it (the
/// multiword fail-closed rule). Each line therefore puts `account_ref` last,
/// after every field an operator needs.
pub(super) struct AccountSwitchLogLine;

impl AccountSwitchLogLine {
    pub(super) fn starting(
        previous_account_id: &str,
        target_account_id: &str,
        target_email: &str,
        running_threads: usize,
    ) -> String {
        format!(
            "Starting account switch previous_ref={} target_ref={} target_email_ref={} [running_threads={}]",
            LogRedactionService::sanitize_field("account_id", previous_account_id),
            LogRedactionService::sanitize_field("account_id", target_account_id),
            LogRedactionService::sanitize_field("email", target_email),
            running_threads
        )
    }

    pub(super) fn recovery_failed(account_id: &str, email: &str, error: &str) -> String {
        format!(
            "Switched but recovery had error: {} email_ref={} account_ref={}",
            error,
            LogRedactionService::sanitize_field("email", email),
            LogRedactionService::sanitize_field("account_id", account_id)
        )
    }

    pub(super) fn switched(
        account_id: &str,
        email: &str,
        recovery_error: &Option<String>,
    ) -> String {
        format!(
            "Successfully switched [recovery_error={:?}] email_ref={} account_ref={}",
            recovery_error,
            LogRedactionService::sanitize_field("email", email),
            LogRedactionService::sanitize_field("account_id", account_id)
        )
    }
}

#[cfg(test)]
#[path = "account_switch_log_line.test.rs"]
mod tests;
