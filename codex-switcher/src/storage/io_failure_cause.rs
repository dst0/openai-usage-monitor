use std::borrow::Cow;
use std::io;

/// Names why a file operation failed without echoing its path or contents.
/// `io::Error`'s own `Display` is not used: a custom error can carry text.
pub(crate) struct IoFailureCause;

impl IoFailureCause {
    /// `"<context> (<cause>)"`, for example
    /// `"Temporary accounts registry could not be created (ENOSPC)"`.
    pub(crate) fn describe(context: &str, error: &io::Error) -> String {
        format!("{context} ({})", Self::name(error))
    }

    /// Opening the shared `auth.json`: a missing file is the signed-out state,
    /// not an unsafe one, so it gets its own message.
    pub(crate) fn describe_auth_open(error: &io::Error) -> String {
        if error.kind() == io::ErrorKind::NotFound {
            return "Active credential file is missing".into();
        }
        Self::describe("Active credential file could not be opened safely", error)
    }

    /// The errno name for an OS error, `errno <n>` for one this table does
    /// not list, and the `io::ErrorKind` name for any other error.
    pub(crate) fn name(error: &io::Error) -> Cow<'static, str> {
        let Some(code) = error.raw_os_error() else {
            return Cow::Owned(format!("{:?}", error.kind()));
        };
        match Self::errno_name(code) {
            Some(name) => Cow::Borrowed(name),
            None => Cow::Owned(format!("errno {code}")),
        }
    }

    fn errno_name(code: i32) -> Option<&'static str> {
        Some(match code {
            libc::EPERM => "EPERM",
            libc::ENOENT => "ENOENT",
            libc::EINTR => "EINTR",
            libc::EIO => "EIO",
            libc::EBADF => "EBADF",
            libc::EAGAIN => "EAGAIN",
            libc::ENOMEM => "ENOMEM",
            libc::EACCES => "EACCES",
            libc::EBUSY => "EBUSY",
            libc::EEXIST => "EEXIST",
            libc::EXDEV => "EXDEV",
            libc::ENOTDIR => "ENOTDIR",
            libc::EISDIR => "EISDIR",
            libc::EINVAL => "EINVAL",
            libc::ENFILE => "ENFILE",
            libc::EMFILE => "EMFILE",
            libc::ETXTBSY => "ETXTBSY",
            libc::EFBIG => "EFBIG",
            libc::ENOSPC => "ENOSPC",
            libc::EROFS => "EROFS",
            libc::EMLINK => "EMLINK",
            libc::ELOOP => "ELOOP",
            libc::ENAMETOOLONG => "ENAMETOOLONG",
            libc::ENOTEMPTY => "ENOTEMPTY",
            libc::EDQUOT => "EDQUOT",
            libc::ESTALE => "ESTALE",
            libc::EDEADLK => "EDEADLK",
            libc::ENOLCK => "ENOLCK",
            libc::EOPNOTSUPP => "EOPNOTSUPP",
            _ => return None,
        })
    }
}

#[cfg(test)]
#[path = "io_failure_cause.test.rs"]
mod tests;
