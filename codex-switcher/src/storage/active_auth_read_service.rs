use super::io_failure_cause::IoFailureCause;
use super::{auth_json_path, lock_wait_budget};
use crate::models::AuthJson;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};

/// Reads the shared `auth.json` through `O_NOFOLLOW`, accepting only a
/// private regular file whose name still points at the opened inode.
pub fn read_active_auth_json() -> Result<AuthJson, String> {
    read_active_auth_json_with_hook(|| {})
}

pub(super) fn read_active_auth_json_with_hook(
    after_open: impl FnOnce(),
) -> Result<AuthJson, String> {
    let path = auth_json_path();
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)
        .map_err(|error| IoFailureCause::describe_auth_open(&error))?;
    let opened = file.metadata().map_err(|error| {
        IoFailureCause::describe("Active credential identity could not be read", &error)
    })?;
    if !opened.is_file() || opened.permissions().mode() & 0o777 != 0o600 {
        return Err("Active credential file is not a private regular file".into());
    }
    lock_wait_budget::lock_file(&file, lock_wait_budget::LockMode::Shared)
        .map_err(|wait| wait.describe(|_| "Active credential file could not be locked".into()))?;
    after_open();

    let mut content = String::new();
    file.read_to_string(&mut content).map_err(|error| {
        IoFailureCause::describe("Active credential file could not be read", &error)
    })?;

    let named = fs::symlink_metadata(&path).map_err(|error| {
        IoFailureCause::describe("Active credential identity changed during read", &error)
    })?;
    if !named.is_file() || named.dev() != opened.dev() || named.ino() != opened.ino() {
        return Err("Active credential identity changed during read".into());
    }

    let auth: AuthJson = serde_json::from_str(&content)
        .map_err(|_| "Active credential file could not be parsed".to_string())?;
    Ok(auth)
}
