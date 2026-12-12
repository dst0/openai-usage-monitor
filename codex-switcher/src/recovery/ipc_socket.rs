use super::ipc_connect_failure::IpcConnectFailure;
use crate::storage;
use std::io::ErrorKind;
use std::os::{
    fd::AsRawFd,
    unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
};

/// Connects to Desktop's IPC router socket after checking its owner and mode.
/// A missing socket or one that refuses connections is `NoListener`.
pub(super) fn connect_verified_socket() -> Result<UnixStream, IpcConnectFailure> {
    let home = storage::codex_home();
    let directory = home.join("ipc");
    let socket = directory.join("ipc.sock");
    // SAFETY: geteuid has no preconditions and cannot mutate memory.
    let expected_uid = unsafe { libc::geteuid() };
    let directory_metadata = directory
        .symlink_metadata()
        .map_err(|error| missing_or_other("Codex IPC directory is unavailable", &error))?;
    let socket_metadata = socket
        .symlink_metadata()
        .map_err(|error| missing_or_other("Codex IPC socket is unavailable", &error))?;
    if !directory_metadata.is_dir()
        || directory_metadata.uid() != expected_uid
        || directory_metadata.mode() & 0o777 != 0o700
        || !socket_metadata.file_type().is_socket()
        || socket_metadata.uid() != expected_uid
        || socket_metadata.mode() & 0o777 != 0o600
    {
        return Err(IpcConnectFailure::Other(
            "Codex IPC ownership or permissions are unsafe".into(),
        ));
    }
    let stream = UnixStream::connect(&socket).map_err(|error| match error.kind() {
        ErrorKind::ConnectionRefused | ErrorKind::NotFound => {
            IpcConnectFailure::NoListener(format!("Codex IPC socket has no listener: {error}"))
        }
        _ => IpcConnectFailure::Other(error.to_string()),
    })?;
    let connected_metadata = socket.symlink_metadata().map_err(|error| {
        IpcConnectFailure::Other(format!(
            "Codex IPC socket changed during connection: {error}"
        ))
    })?;
    if !connected_metadata.file_type().is_socket()
        || connected_metadata.uid() != expected_uid
        || connected_metadata.mode() & 0o777 != 0o600
        || connected_metadata.dev() != socket_metadata.dev()
        || connected_metadata.ino() != socket_metadata.ino()
    {
        return Err(IpcConnectFailure::Other(
            "Codex IPC socket changed during connection".into(),
        ));
    }
    let mut peer_uid = 0;
    let mut peer_gid = 0;
    // SAFETY: the descriptor is a live Unix stream and both output pointers
    // refer to initialized uid_t/gid_t values owned by this stack frame.
    let peer_result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut peer_uid, &mut peer_gid) };
    if peer_result != 0 || peer_uid != expected_uid {
        return Err(IpcConnectFailure::Other(
            "Codex IPC peer identity is unsafe".into(),
        ));
    }
    Ok(stream)
}

fn missing_or_other(context: &str, error: &std::io::Error) -> IpcConnectFailure {
    let detail = format!("{context}: {error}");
    if error.kind() == ErrorKind::NotFound {
        IpcConnectFailure::NoListener(detail)
    } else {
        IpcConnectFailure::Other(detail)
    }
}

#[cfg(test)]
#[path = "ipc_socket.test.rs"]
mod tests;
