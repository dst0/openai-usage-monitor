use super::BindingMismatch;
use crate::distribution::LogRedactionService;
use crate::recovery::dispatch_mark_error::DispatchMarkError;

fn every_variant() -> Vec<BindingMismatch> {
    vec![
        BindingMismatch::AccountsFileUnreadable,
        BindingMismatch::AuthFileUnreadable,
        BindingMismatch::ActiveAuthUnresolved(
            "Active Desktop tokens match a different saved account".into(),
        ),
        BindingMismatch::ActiveAccountUnset,
        BindingMismatch::WindowHelperUnavailable,
        BindingMismatch::DesktopProcessNotSingle,
        BindingMismatch::DesktopProcessUnreadable,
        BindingMismatch::DesktopSessionMissing,
        BindingMismatch::DesktopSessionUnknownAccount,
        BindingMismatch::DesktopSessionAuthDiffers,
        BindingMismatch::DesktopSessionProcessDiffers,
        BindingMismatch::DesktopProcessChanged,
        BindingMismatch::OwnerAccountDiffers,
        BindingMismatch::AuthRotationAccountDiffers,
        BindingMismatch::StartAccountChanged,
        BindingMismatch::StartProcessChanged,
    ]
}

#[test]
fn every_code_is_distinct_and_plain() {
    let codes: Vec<&str> = every_variant().iter().map(BindingMismatch::code).collect();
    let mut unique = codes.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), codes.len(), "{codes:?}");
    for code in codes {
        assert!(
            code.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "{code}"
        );
    }
}

#[test]
fn a_dispatch_refusal_logs_its_binding_part_through_redaction() {
    for mismatch in every_variant() {
        let code = mismatch.code();
        let error = DispatchMarkError::BindingRefused(mismatch).to_string();
        assert!(error.contains(&format!("(binding={code}")), "{error}");
        let line = crate::recovery::recovery_log_line::RecoveryLogLine::failed(
            "01a098c2-0fae-74d2-a80c-45d89e910e79",
            &error,
        );
        let sanitized = LogRedactionService::sanitize_text(&line);
        assert!(
            sanitized.contains(&format!("binding={code}")),
            "{sanitized}"
        );
    }
}

#[test]
fn only_the_unresolved_auth_carries_its_fixed_detail() {
    let detail = BindingMismatch::ActiveAuthUnresolved(
        "Active Desktop account identity is ambiguous".into(),
    );
    assert_eq!(
        detail.to_string(),
        "active_auth_unresolved (Active Desktop account identity is ambiguous)"
    );
    assert_eq!(
        BindingMismatch::OwnerAccountDiffers.to_string(),
        "owner_account_differs"
    );
}
