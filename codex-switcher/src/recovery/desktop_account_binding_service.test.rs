use super::{session_matches_binding, verified_with};
use crate::distribution::{DesktopAppSession, WindowProcessIdentity};
use chrono::{Duration, Utc};
use std::cell::Cell;

#[test]
fn stale_or_invalid_desktop_session_cannot_bind_a_new_process() {
    let now = Utc::now();
    let birth = format!("{}:000000", (now - Duration::seconds(60)).timestamp());
    let mut session = DesktopAppSession::new("desktop-account");
    session.updated_at = (now - Duration::seconds(30)).to_rfc3339();
    assert!(session.matches_process_lifetime(&birth));
    session.updated_at = (now - Duration::seconds(90)).to_rfc3339();
    assert!(!session.matches_process_lifetime(&birth));
    session.updated_at = (now + Duration::seconds(30)).to_rfc3339();
    assert!(!session.matches_process_lifetime(&birth));
    session.updated_at = now.to_rfc3339();
    assert!(!session.matches_process_lifetime("invalid"));
}

#[test]
fn managed_session_requires_exact_process_birth_and_expected_cli_account() {
    let process = WindowProcessIdentity::new(9999, "123:456789").unwrap();
    let session = DesktopAppSession::bound("desktop-account", "cli-account", process.clone());
    assert!(session_matches_binding(
        &session,
        &process,
        Some("cli-account")
    ));
    assert!(!session_matches_binding(
        &session,
        &process,
        Some("other-cli")
    ));
    assert!(!session_matches_binding(&session, &process, None));
    assert!(!session_matches_binding(
        &session,
        &WindowProcessIdentity::new(9999, "123:456790").unwrap(),
        Some("cli-account")
    ));
    assert!(!session_matches_binding(
        &DesktopAppSession::new("desktop-account"),
        &process,
        Some("cli-account")
    ));
}

#[test]
fn deferred_binding_checks_live_process_and_saved_session_at_both_reads() {
    let birth = format!(
        "{}:000000",
        (Utc::now() - Duration::seconds(60)).timestamp()
    );
    let process = WindowProcessIdentity::new(9999, birth).unwrap();
    let session = DesktopAppSession::bound("desktop-account", "cli-account", process.clone());
    let checks = Cell::new(0);
    assert_eq!(
        verified_with(
            Some("cli-account"),
            || vec![9999],
            |_| {
                checks.set(checks.get() + 1);
                Some(process.clone())
            },
            || Some(session.clone()),
            |id| id == "desktop-account",
        ),
        Some("desktop-account".into())
    );
    assert_eq!(checks.get(), 2);
    assert!(verified_with(
        Some("cli-account"),
        || vec![9999, 10000],
        |_| panic!("multiple Desktop processes must stop inspection"),
        || Some(session.clone()),
        |_| true,
    )
    .is_none());
    assert!(verified_with(
        Some("cli-account"),
        || vec![9999],
        |_| Some(process.clone()),
        || Some(session.clone()),
        |_| false,
    )
    .is_none());
    assert!(verified_with(
        Some("cli-account"),
        || vec![9999],
        |_| None,
        || Some(session.clone()),
        |_| true,
    )
    .is_none());
    assert!(verified_with(
        Some("cli-account"),
        || vec![9999],
        |_| Some(process.clone()),
        || None,
        |_| true,
    )
    .is_none());
    let reads = Cell::new(0);
    assert!(verified_with(
        Some("cli-account"),
        || vec![9999],
        |_| {
            reads.set(reads.get() + 1);
            if reads.get() == 1 {
                Some(process.clone())
            } else {
                Some(WindowProcessIdentity::new(9999, "1:000000").unwrap())
            }
        },
        || Some(session.clone()),
        |_| true,
    )
    .is_none());
    let pid_reads = Cell::new(0);
    assert!(verified_with(
        Some("cli-account"),
        || {
            pid_reads.set(pid_reads.get() + 1);
            vec![if pid_reads.get() == 1 { 9999 } else { 10000 }]
        },
        |_| Some(process.clone()),
        || Some(session.clone()),
        |_| true,
    )
    .is_none());
}

#[test]
fn each_failed_session_check_names_its_part() {
    use super::{verified_reason_with, BindingMismatch};
    let birth = format!(
        "{}:000000",
        (Utc::now() - Duration::seconds(60)).timestamp()
    );
    let process = WindowProcessIdentity::new(9999, birth).unwrap();
    let other = WindowProcessIdentity::new(9999, "1:000000").unwrap();
    let bound = || DesktopAppSession::bound("desktop-account", "cli-account", process.clone());
    let check = |pids: Vec<Vec<u32>>,
                 inspected: Vec<Option<WindowProcessIdentity>>,
                 session: Option<DesktopAppSession>,
                 known: bool,
                 cli: Option<&str>| {
        let pid_reads = std::cell::RefCell::new(pids.into_iter());
        let inspections = std::cell::RefCell::new(inspected.into_iter());
        verified_reason_with(
            cli,
            || pid_reads.borrow_mut().next().unwrap_or_default(),
            |_| inspections.borrow_mut().next().flatten(),
            || session,
            |_| known,
        )
    };
    let ok = Some(process.clone());
    assert_eq!(
        check(
            vec![vec![9999], vec![9999]],
            vec![ok.clone(), ok.clone()],
            Some(bound()),
            true,
            Some("cli-account")
        ),
        Ok("desktop-account".into())
    );
    for (expected, result) in [
        (
            BindingMismatch::DesktopProcessNotSingle,
            check(
                vec![vec![9999, 9998]],
                vec![],
                Some(bound()),
                true,
                Some("cli-account"),
            ),
        ),
        (
            BindingMismatch::DesktopProcessUnreadable,
            check(
                vec![vec![9999]],
                vec![None],
                Some(bound()),
                true,
                Some("cli-account"),
            ),
        ),
        (
            BindingMismatch::DesktopSessionMissing,
            check(
                vec![vec![9999]],
                vec![ok.clone()],
                None,
                true,
                Some("cli-account"),
            ),
        ),
        (
            BindingMismatch::DesktopSessionUnknownAccount,
            check(
                vec![vec![9999]],
                vec![ok.clone()],
                Some(bound()),
                false,
                Some("cli-account"),
            ),
        ),
        (
            BindingMismatch::DesktopSessionAuthDiffers,
            check(
                vec![vec![9999]],
                vec![ok.clone()],
                Some(bound()),
                true,
                Some("other-cli"),
            ),
        ),
        (
            BindingMismatch::DesktopSessionAuthDiffers,
            check(
                vec![vec![9999]],
                vec![ok.clone()],
                Some(bound()),
                true,
                None,
            ),
        ),
        (
            BindingMismatch::DesktopSessionProcessDiffers,
            check(
                vec![vec![9999]],
                vec![Some(other.clone())],
                Some(bound()),
                true,
                Some("cli-account"),
            ),
        ),
        (
            BindingMismatch::DesktopProcessChanged,
            check(
                vec![vec![9999]],
                vec![ok.clone(), Some(other.clone())],
                Some(bound()),
                true,
                Some("cli-account"),
            ),
        ),
        (
            BindingMismatch::DesktopProcessChanged,
            check(
                vec![vec![9999], vec![9998]],
                vec![ok.clone(), ok.clone()],
                Some(bound()),
                true,
                Some("cli-account"),
            ),
        ),
    ] {
        assert_eq!(result, Err(expected));
    }
}
