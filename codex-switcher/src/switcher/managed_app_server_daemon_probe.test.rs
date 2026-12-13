use super::{live_process_start, parse_birth, ManagedAppServerDaemonProbe};
use crate::storage::test_codex_home::TestCodexHome;
use crate::switcher::managed_app_server_daemon_state::ManagedAppServerDaemonState;
use std::{fs, path::Path};

/// A synthetic record in the shape `codex app-server daemon start` writes
/// (0.171.0-alpha.13 and 0.177.1): no real PID, boot ID, or digest.
fn write_record(home: &Path, contents: &str) {
    let directory = home.join("app-server-daemon");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("daemon.pid"), contents).unwrap();
}

fn record(pid: u32, seconds: u64, microseconds: u32) -> String {
    serde_json::json!({
        "pid": pid,
        "processStartTime": "Thu Jan  1 00:00:00 2026",
        "processIdentity": {
            "bootId": "00000000-0000-0000-0000-000000000000",
            "uniqueId": 1,
            "startSeconds": seconds,
            "startMicroseconds": microseconds
        },
        "executableIdentity": { "digest": [0], "path_digest": [0] }
    })
    .to_string()
}

fn state_with(home: &Path, start: Option<(u64, u32)>) -> ManagedAppServerDaemonState {
    ManagedAppServerDaemonProbe::new(home, |_| Ok(start)).state()
}

#[test]
fn no_record_means_no_daemon() {
    let home = TestCodexHome::new("daemon");
    assert_eq!(
        state_with(home.path(), Some((1, 0))),
        ManagedAppServerDaemonState::NotRunning
    );
}

#[test]
fn a_record_whose_process_has_its_start_time_is_the_running_daemon() {
    let home = TestCodexHome::new("daemon");
    write_record(home.path(), &record(4242, 1_796_992_810, 482_154));
    let probe = ManagedAppServerDaemonProbe::new(home.path(), |pid| {
        assert_eq!(pid, 4242, "checks the recorded PID");
        Ok(Some((1_796_992_810, 482_154)))
    });
    assert_eq!(
        probe.state(),
        ManagedAppServerDaemonState::Running {
            pid: 4242,
            started_at_secs: 1_796_992_810
        }
    );
}

#[test]
fn a_recycled_pid_or_a_gone_process_is_no_daemon() {
    let home = TestCodexHome::new("daemon");
    write_record(home.path(), &record(4242, 1_796_992_810, 482_154));
    for start in [
        Some((1_796_992_810, 482_155)),
        Some((1_796_999_999, 482_154)),
        None,
    ] {
        assert_eq!(
            state_with(home.path(), start),
            ManagedAppServerDaemonState::NotRunning,
            "{start:?}"
        );
    }
}

#[test]
fn a_record_without_a_usable_identity_is_unknown() {
    let home = TestCodexHome::new("daemon");
    for contents in [
        "not json".to_string(),
        serde_json::json!({ "pid": 4242 }).to_string(),
        serde_json::json!({ "pid": 1, "processIdentity": { "startSeconds": 1, "startMicroseconds": 0 } })
            .to_string(),
        serde_json::json!({ "pid": 4242, "processIdentity": { "startSeconds": "1", "startMicroseconds": 0 } })
            .to_string(),
    ] {
        write_record(home.path(), &contents);
        assert!(
            matches!(
                state_with(home.path(), Some((1, 0))),
                ManagedAppServerDaemonState::Unknown(_)
            ),
            "{contents}"
        );
    }
}

#[test]
fn a_symlinked_record_is_unknown_and_never_followed() {
    let home = TestCodexHome::new("daemon");
    let target = home.path().join("elsewhere.pid");
    fs::write(&target, record(4242, 1, 0)).unwrap();
    fs::create_dir_all(home.path().join("app-server-daemon")).unwrap();
    std::os::unix::fs::symlink(&target, home.path().join("app-server-daemon/daemon.pid")).unwrap();
    let probe = ManagedAppServerDaemonProbe::new(home.path(), |_| -> Result<_, String> {
        panic!("a record that was not read must not name a process")
    });
    assert!(matches!(
        probe.state(),
        ManagedAppServerDaemonState::Unknown(_)
    ));
}

#[test]
fn an_oversized_record_is_unknown() {
    let home = TestCodexHome::new("daemon");
    write_record(home.path(), &" ".repeat(16 * 1024 + 1));
    assert!(matches!(
        state_with(home.path(), Some((1, 0))),
        ManagedAppServerDaemonState::Unknown(_)
    ));
}

#[test]
fn a_record_that_is_a_directory_is_unknown() {
    let home = TestCodexHome::new("daemon");
    fs::create_dir_all(home.path().join("app-server-daemon/daemon.pid")).unwrap();
    assert!(matches!(
        state_with(home.path(), Some((1, 0))),
        ManagedAppServerDaemonState::Unknown(_)
    ));
}

#[test]
fn out_of_range_identities_are_unknown() {
    let home = TestCodexHome::new("daemon");
    for contents in [
        r#"{"pid":0,"processIdentity":{"startSeconds":1,"startMicroseconds":0}}"#,
        r#"{"pid":4294967296,"processIdentity":{"startSeconds":1,"startMicroseconds":0}}"#,
        r#"{"pid":-5,"processIdentity":{"startSeconds":1,"startMicroseconds":0}}"#,
        r#"{"pid":4242,"processIdentity":{"startSeconds":1,"startMicroseconds":4294967296}}"#,
        r#"{"pid":4242,"processIdentity":{"startSeconds":1,"startMicroseconds":-1}}"#,
        r#"{"pid":4242,"processIdentity":{"startSeconds":1.5,"startMicroseconds":0}}"#,
    ] {
        write_record(home.path(), contents);
        assert!(
            matches!(
                state_with(home.path(), Some((1, 0))),
                ManagedAppServerDaemonState::Unknown(_)
            ),
            "{contents}"
        );
    }
}

#[test]
fn a_start_time_the_kernel_cannot_give_is_unknown_not_absent() {
    let home = TestCodexHome::new("daemon");
    write_record(home.path(), &record(4242, 1_796_992_810, 482_154));
    let probe = ManagedAppServerDaemonProbe::new(home.path(), |_| {
        Err("Could not read Codex process birth identity".to_string())
    });
    assert_eq!(
        probe.state(),
        ManagedAppServerDaemonState::Unknown("Could not read Codex process birth identity".into())
    );
}

#[test]
fn the_kernel_birth_token_splits_into_seconds_and_microseconds() {
    assert_eq!(
        parse_birth("1796992810:482154"),
        Some((1_796_992_810, 482_154))
    );
    assert_eq!(parse_birth("1796992810:000007"), Some((1_796_992_810, 7)));
    for token in ["1796992810", "abc:1", "1:abc", ":", "", "1:4294967296"] {
        assert_eq!(parse_birth(token), None, "{token:?}");
    }
}

#[test]
fn the_live_start_time_lookup_is_forbidden_in_tests() {
    crate::test_live_system::assert_forbidden("process start time (proc_pidinfo)", || {
        let _ = live_process_start(std::process::id());
    });
}
