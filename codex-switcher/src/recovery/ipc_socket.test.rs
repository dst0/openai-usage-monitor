use super::connect_verified_socket;
use crate::recovery::ipc_connect_failure::IpcConnectFailure;
use crate::storage::test_codex_home::TestCodexHome;
use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::{Path, PathBuf},
};

/// The router's socket directory and socket path inside the test home, with
/// the modes Desktop gives them.
fn router_dir(home: &Path) -> PathBuf {
    let directory = home.join("ipc");
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    directory
}

fn bind_private(socket: &Path) -> UnixListener {
    let listener = UnixListener::bind(socket).unwrap();
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600)).unwrap();
    listener
}

#[test]
fn a_missing_ipc_directory_has_no_listener() {
    let _home = TestCodexHome::new("ipc");
    assert!(matches!(
        connect_verified_socket(),
        Err(IpcConnectFailure::NoListener(_))
    ));
}

#[test]
fn a_missing_socket_has_no_listener() {
    let home = TestCodexHome::new("ipc");
    router_dir(home.path());
    assert!(matches!(
        connect_verified_socket(),
        Err(IpcConnectFailure::NoListener(_))
    ));
}

#[test]
fn a_stale_socket_left_by_an_earlier_desktop_refuses_and_has_no_listener() {
    // ChatGPT 26.1209.22210 leaves the socket file of an earlier build in
    // place, with Desktop's modes, while nothing listens on it.
    let home = TestCodexHome::new("ipc");
    let socket = router_dir(home.path()).join("ipc.sock");
    drop(bind_private(&socket));
    assert!(socket.exists(), "the stale socket file stays behind");
    let Err(IpcConnectFailure::NoListener(detail)) = connect_verified_socket() else {
        panic!("a refused connection must be NoListener");
    };
    assert!(detail.contains("no listener"), "{detail}");
}

#[test]
fn a_listening_socket_connects() {
    let home = TestCodexHome::new("ipc");
    let socket = router_dir(home.path()).join("ipc.sock");
    let _listener = bind_private(&socket);
    assert!(connect_verified_socket().is_ok());
}

#[test]
fn an_unsafe_socket_mode_is_not_a_missing_listener() {
    let home = TestCodexHome::new("ipc");
    let socket = router_dir(home.path()).join("ipc.sock");
    let _listener = bind_private(&socket);
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o666)).unwrap();
    assert!(matches!(
        connect_verified_socket(),
        Err(IpcConnectFailure::Other(_))
    ));
}
