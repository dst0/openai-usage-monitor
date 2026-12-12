use super::{
    desktop_ipc_readiness_service::DesktopIpcReadinessService,
    desktop_ipc_router_gate::{DesktopIpcRouterGate, DESKTOP_IPC_ROUTER_ABSENT},
    ipc_protocol::{read_ipc_frame, write_ipc_frame},
};
use crate::storage::test_codex_home::TestCodexHome;
use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};

/// A socket file left by an earlier Desktop build, which nothing listens on,
/// exactly as ChatGPT 26.1209.22210 leaves `~/.codex/ipc/ipc.sock`.
fn stale_router_socket(home: &Path) {
    let socket = router_socket(home);
    drop(UnixListener::bind(&socket).unwrap());
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
}

fn router_socket(home: &Path) -> PathBuf {
    let directory = home.join("ipc");
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let socket = directory.join("ipc.sock");
    // macOS limits a socket path to 103 bytes; a longer TMPDIR would make
    // bind fail for a reason unrelated to the behavior under test.
    assert!(socket.as_os_str().len() < 104, "{}", socket.display());
    socket
}

/// Accepts one connection on `listener` and answers `initialize`.
fn answer_initialize(listener: UnixListener) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_ipc_frame(&mut stream).unwrap();
        assert_eq!(request["method"], "initialize");
        write_ipc_frame(
            &mut stream,
            &serde_json::json!({
                "type": "response",
                "requestId": request["requestId"],
                "resultType": "success",
                "result": { "clientId": "router-client" }
            }),
        )
        .unwrap();
    })
}

fn desktop_running_for(age: Duration) -> DesktopIpcRouterGate {
    let now = SystemTime::now();
    DesktopIpcRouterGate::fixed(Some(now - age), now)
}

fn switcher_log(home: &Path) -> String {
    fs::read_to_string(home.join("log/switcher.log")).unwrap_or_default()
}

#[test]
fn the_switch_preflight_names_an_absent_router_at_once() {
    let home = TestCodexHome::new("ipc");
    stale_router_socket(home.path());
    let gate = desktop_running_for(Duration::from_secs(3600));
    let started = Instant::now();
    let error = DesktopIpcReadinessService::new(&gate)
        .preflight_dispatch(Duration::from_secs(30))
        .unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "waited {:?} instead of failing at once",
        started.elapsed()
    );
    assert!(error.starts_with(DESKTOP_IPC_ROUTER_ABSENT), "{error}");
    assert!(error.contains("quit ChatGPT yourself"), "{error}");
}

#[test]
fn the_switch_preflight_still_waits_for_a_starting_desktop() {
    let home = TestCodexHome::new("ipc");
    stale_router_socket(home.path());
    let gate = desktop_running_for(Duration::from_secs(2));
    let started = Instant::now();
    let error = DesktopIpcReadinessService::new(&gate)
        .preflight_dispatch(Duration::from_millis(600))
        .unwrap_err();
    assert!(started.elapsed() >= Duration::from_millis(600));
    assert!(error.contains("did not become ready"), "{error}");
    assert!(!error.contains(DESKTOP_IPC_ROUTER_ABSENT), "{error}");
}

#[test]
fn the_switch_preflight_accepts_a_router_that_answers() {
    let home = TestCodexHome::new("ipc");
    let listener = UnixListener::bind(router_socket(home.path())).unwrap();
    fs::set_permissions(
        home.path().join("ipc/ipc.sock"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    let router = answer_initialize(listener);
    // A gate that would call any missing listener absent: it must never be
    // consulted when the router answers.
    let gate = desktop_running_for(Duration::from_secs(3600));
    DesktopIpcReadinessService::new(&gate)
        .preflight_dispatch(Duration::from_secs(5))
        .unwrap();
    router.join().unwrap();
}

#[test]
fn window_restore_goes_on_at_once_without_a_router_and_logs_why() {
    let home = TestCodexHome::new("ipc");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    stale_router_socket(home.path());
    let gate = desktop_running_for(Duration::from_secs(3600));
    let started = Instant::now();
    DesktopIpcReadinessService::new(&gate)
        .wait_for_window_restore(Duration::from_secs(90))
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    let log = switcher_log(home.path());
    assert!(
        log.contains("WINDOW_RESTORE_WITHOUT_IPC_ROUTER reason=DESKTOP_IPC_ROUTER_ABSENT"),
        "{log}"
    );
}

#[test]
fn window_restore_still_fails_when_a_starting_desktop_never_answers() {
    let home = TestCodexHome::new("ipc");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    stale_router_socket(home.path());
    let gate = desktop_running_for(Duration::from_secs(1));
    let error = DesktopIpcReadinessService::new(&gate)
        .wait_for_window_restore(Duration::from_millis(400))
        .unwrap_err();
    assert!(error.contains("did not become ready"), "{error}");
    assert!(!switcher_log(home.path()).contains("WINDOW_RESTORE_WITHOUT_IPC_ROUTER"));
}

#[test]
fn a_starting_desktop_whose_router_opens_late_is_reached() {
    let home = TestCodexHome::new("ipc");
    stale_router_socket(home.path());
    let socket = home.path().join("ipc/ipc.sock");
    let opener = thread::spawn(move || {
        thread::sleep(Duration::from_millis(400));
        fs::remove_file(&socket).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
        answer_initialize(listener).join().unwrap();
    });
    let gate = desktop_running_for(Duration::from_secs(5));
    DesktopIpcReadinessService::new(&gate)
        .preflight_dispatch(Duration::from_secs(10))
        .unwrap();
    opener.join().unwrap();
}

#[test]
fn the_window_preflight_accepts_an_absent_router_without_logging_a_restore() {
    let home = TestCodexHome::new("ipc");
    crate::distribution::monitor_log_lifecycle_lock::MonitorLogLifecycleLock::ensure(home.path())
        .unwrap();
    stale_router_socket(home.path());
    let gate = desktop_running_for(Duration::from_secs(3600));
    DesktopIpcReadinessService::new(&gate)
        .preflight_window_restore(Duration::from_secs(30))
        .unwrap();
    assert!(!switcher_log(home.path()).contains("WINDOW_RESTORE_WITHOUT_IPC_ROUTER"));
    let young = desktop_running_for(Duration::from_secs(1));
    let error = DesktopIpcReadinessService::new(&young)
        .preflight_window_restore(Duration::from_millis(300))
        .unwrap_err();
    assert!(error.contains("did not become ready"), "{error}");
}
