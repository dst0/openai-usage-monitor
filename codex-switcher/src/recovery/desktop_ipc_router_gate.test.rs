use super::{
    desktop_ipc_router_gate::{
        desktop_started_at_from, DesktopIpcRouterGate, DESKTOP_IPC_ROUTER_ABSENT,
        DESKTOP_IPC_ROUTER_STARTUP_GRACE,
    },
    ipc_connect_failure::IpcConnectFailure,
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, SystemTime},
};

fn no_listener() -> IpcConnectFailure {
    IpcConnectFailure::NoListener("Codex IPC socket has no listener: refused".into())
}

fn gate_for_desktop_age(age: Duration) -> DesktopIpcRouterGate {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    DesktopIpcRouterGate::fixed(Some(now - age), now)
}

#[test]
fn no_listener_after_the_startup_grace_is_a_named_absent_router() {
    let IpcConnectFailure::RouterAbsent(reason) =
        gate_for_desktop_age(Duration::from_secs(600)).judge(no_listener())
    else {
        panic!("a Desktop past its startup grace without a listener has no router");
    };
    assert!(reason.starts_with(DESKTOP_IPC_ROUTER_ABSENT), "{reason}");
    assert!(reason.contains("ChatGPT has run for 600s"), "{reason}");
    assert!(
        reason.contains("refused"),
        "keeps the socket detail: {reason}"
    );
    assert!(reason.contains("recovery is unavailable"), "{reason}");
    let line = format!("RECOVERY_FAILED reason={reason}");
    assert_eq!(
        crate::distribution::LogRedactionService::sanitize_text(&line),
        line,
        "the code and its explanation survive log redaction"
    );
}

#[test]
fn the_grace_boundary_decides_between_waiting_and_absence() {
    let at_grace = gate_for_desktop_age(DESKTOP_IPC_ROUTER_STARTUP_GRACE).judge(no_listener());
    assert!(matches!(at_grace, IpcConnectFailure::RouterAbsent(_)));
    let just_before =
        gate_for_desktop_age(DESKTOP_IPC_ROUTER_STARTUP_GRACE - Duration::from_secs(1))
            .judge(no_listener());
    assert_eq!(
        just_before,
        no_listener(),
        "a starting Desktop may still open it"
    );
}

#[test]
fn no_single_running_desktop_keeps_the_callers_wait() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let gate = DesktopIpcRouterGate::fixed(None, now);
    assert_eq!(gate.judge(no_listener()), no_listener());
}

#[test]
fn a_start_time_in_the_future_keeps_the_callers_wait() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let gate = DesktopIpcRouterGate::fixed(Some(now + Duration::from_secs(60)), now);
    assert_eq!(gate.judge(no_listener()), no_listener());
}

#[test]
fn other_failures_are_never_taken_for_an_absent_router() {
    let gate = gate_for_desktop_age(Duration::from_secs(600));
    let unsafe_socket =
        IpcConnectFailure::Other("Codex IPC ownership or permissions are unsafe".into());
    assert_eq!(gate.judge(unsafe_socket.clone()), unsafe_socket);
}

#[test]
fn the_live_gate_reads_the_process_table_only_for_a_missing_listener() {
    let other = IpcConnectFailure::Other("handshake failed".into());
    assert_eq!(DesktopIpcRouterGate::live().judge(other.clone()), other);
    crate::test_live_system::assert_forbidden("process table (/bin/ps)", || {
        DesktopIpcRouterGate::live().judge(no_listener())
    });
}

#[test]
fn the_grace_covers_the_ninety_seconds_callers_gave_a_router_build_to_start() {
    // A shorter grace could call a slow cold start of a router build absent
    // and drop the retry intent of every recovery target.
    assert!(DESKTOP_IPC_ROUTER_STARTUP_GRACE >= Duration::from_secs(90));
}

#[test]
fn one_wait_reads_the_desktop_start_time_once() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let reads = Rc::new(Cell::new(0));
    let counter = reads.clone();
    let gate = DesktopIpcRouterGate::with_probes(
        move || {
            counter.set(counter.get() + 1);
            Some(now - Duration::from_secs(10))
        },
        move || now,
    );
    for _ in 0..5 {
        assert_eq!(gate.judge(no_listener()), no_listener());
    }
    assert_eq!(
        reads.get(),
        1,
        "a retry loop must not scan the process table each time"
    );
}

#[test]
fn no_single_desktop_is_looked_up_again_on_the_next_attempt() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let reads = Rc::new(Cell::new(0));
    let counter = reads.clone();
    let gate = DesktopIpcRouterGate::with_probes(
        move || {
            counter.set(counter.get() + 1);
            (counter.get() > 1).then_some(now - Duration::from_secs(600))
        },
        move || now,
    );
    assert_eq!(
        gate.judge(no_listener()),
        no_listener(),
        "Desktop not up yet"
    );
    assert!(matches!(
        gate.judge(no_listener()),
        IpcConnectFailure::RouterAbsent(_)
    ));
    assert_eq!(reads.get(), 2);
}

#[test]
fn the_start_time_comes_from_the_single_main_process_birth_token() {
    let birth = |pid: u32| {
        assert_eq!(pid, 4242);
        Ok("1796992810:482154".to_string())
    };
    assert_eq!(
        desktop_started_at_from(Ok(vec![4242]), birth),
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_992_810))
    );
}

#[test]
fn an_unclear_desktop_process_gives_no_start_time() {
    let birth = |_: u32| Ok("1796992810:482154".to_string());
    assert_eq!(desktop_started_at_from(Ok(vec![]), birth), None);
    assert_eq!(desktop_started_at_from(Ok(vec![4242, 4243]), birth), None);
    assert_eq!(
        desktop_started_at_from(Err("ps failed".into()), birth),
        None
    );
    for token in ["1796992810", "abc:000001", ":1", ""] {
        assert_eq!(
            desktop_started_at_from(Ok(vec![4242]), |_| Ok(token.to_string())),
            None,
            "{token:?}"
        );
    }
    assert_eq!(
        desktop_started_at_from(Ok(vec![4242]), |_| Err("gone".to_string())),
        None
    );
}
