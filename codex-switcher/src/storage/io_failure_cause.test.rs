use super::IoFailureCause;
use std::io;

#[test]
fn names_the_errnos_seen_in_monitor_logs() {
    for (code, name) in [
        (libc::ENOENT, "ENOENT"),
        (libc::ELOOP, "ELOOP"),
        (libc::ENOSPC, "ENOSPC"),
        (libc::EACCES, "EACCES"),
        (libc::EMFILE, "EMFILE"),
        (libc::EDQUOT, "EDQUOT"),
        (libc::EEXIST, "EEXIST"),
        (libc::EROFS, "EROFS"),
    ] {
        assert_eq!(
            IoFailureCause::name(&io::Error::from_raw_os_error(code)),
            name
        );
    }
}

#[test]
fn an_unlisted_errno_keeps_its_number() {
    let error = io::Error::from_raw_os_error(libc::EHOSTDOWN);
    assert_eq!(
        IoFailureCause::name(&error),
        format!("errno {}", libc::EHOSTDOWN)
    );
}

/// A custom error's message may contain a path or file content, so only the
/// kind is used.
#[test]
fn a_custom_error_contributes_only_its_kind() {
    let error = io::Error::new(io::ErrorKind::UnexpectedEof, "/synthetic/secret/path");
    assert_eq!(
        IoFailureCause::describe("Status file could not be read", &error),
        "Status file could not be read (UnexpectedEof)"
    );
}

#[test]
fn describe_appends_the_cause_in_parentheses() {
    assert_eq!(
        IoFailureCause::describe(
            "Temporary accounts registry could not be created",
            &io::Error::from_raw_os_error(libc::ENOSPC)
        ),
        "Temporary accounts registry could not be created (ENOSPC)"
    );
}
