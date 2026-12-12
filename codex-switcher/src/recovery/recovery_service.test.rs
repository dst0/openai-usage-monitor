use super::{
    ipc_connect_failure::IpcConnectFailure,
    manifest_store::{
        finalize_target, load_manifest, prune_ineligible_targets_with, write_manifest,
    },
    observer::Observer,
    pending_target::PendingTarget,
    recovery_checkpoint::checkpoint_targets_with,
    recovery_mode::RecoveryMode,
    recovery_service::finalize_recovery_target,
    recovery_target::{record_target_state_at, RecoveryTarget},
    target_failure_policy::{
        mark_channel_unavailable, mark_dispatch_failure, mark_pre_dispatch_channel_failure,
        mark_unreachable_targets,
    },
    test_thread_index::indexed_before_the_pass,
};
use crate::switcher::ThreadRolloutState;
use crate::{distribution::WindowProcessIdentity, recovery::RecoveryBanner};
use std::{io::Write, time::Instant};

#[test]
fn failed_explicit_claim_keeps_older_owner_binding_through_manifest_finalize() {
    let env = crate::distribution::test_helper::TestEnv::new("explicit_claim_finalize");
    let id = "01a098c2-0fae-74d2-a80c-45d89e910e79";
    let original = PendingTarget {
        id: id.into(),
        offset: Some(42),
        awaiting_owner: true,
        captured_restart: true,
        owner_account_id: Some("original-account".into()),
        auth_rotation: None,
    };
    write_manifest(std::slice::from_ref(&original)).unwrap();
    let mut manifest = load_manifest().unwrap();
    let (view, claimed) = checkpoint_targets_with(
        &mut manifest,
        &[id.into()],
        RecoveryMode::ExplicitTarget,
        Some("operation-account"),
        |_| Some(84),
    )
    .unwrap();
    assert_eq!(view[0].offset, Some(84));
    assert!(!view[0].awaiting_owner);
    assert_eq!(manifest[0], original);
    write_manifest(&manifest).unwrap();

    let rollout = env.home().join("rollout.jsonl");
    std::fs::write(&rollout, b"checkpoint\n").unwrap();
    let target = RecoveryTarget {
        id: id.into(),
        state: ThreadRolloutState::InterruptedByQuota,
        writer_locked: false,
        observer: Observer::checkpoint(rollout).unwrap(),
        scan_complete: true,
        existing_queue: 0,
        mounted_by_recovery: false,
        owner_unavailable: false,
        account_mismatch: true,
        auth_rotation_eligible: false,
        dispatched: false,
        completed: false,
        failure: Some("Active Desktop account changed".into()),
        deadline: Instant::now(),
        execution_deadline_set: false,
        expected_turn_id: None,
        proof_observed_at: None,
    };
    finalize_recovery_target(
        &mut manifest,
        &target,
        Some("operation-account"),
        claimed.contains(&id.to_string()),
    );
    prune_ineligible_targets_with(env.home(), &mut manifest, indexed_before_the_pass()).unwrap();
    write_manifest(&manifest).unwrap();
    assert_eq!(load_manifest().unwrap(), vec![original]);

    drop(env);
}

#[test]
fn foreground_recovery_scans_large_checkpoint_in_bounded_steps_before_claiming_proof() {
    let home = std::env::temp_dir().join(format!("codex-foreground-scan-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let rollout = home.join("rollout.jsonl");
    std::fs::write(&rollout, b"checkpoint\n").unwrap();
    let checkpoint = std::fs::metadata(&rollout).unwrap().len();
    let mut writer = std::fs::OpenOptions::new()
        .append(true)
        .open(&rollout)
        .unwrap();
    let record = format!(
        "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"padding\":\"{}\"}}}}\n",
        "x".repeat(8 * 1024)
    );
    for _ in 0..(32 * 1024 * 1024_usize).div_ceil(record.len()) {
        writer.write_all(record.as_bytes()).unwrap();
    }
    writer.write_all(b"{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\",\"turn_id\":\"new-turn\"}}\n").unwrap();
    writer
        .write_all(b"{\"type\":\"response_item\",\"payload\":{\"type\":\"reasoning\"}}\n")
        .unwrap();
    writer.write_all(b"{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"turn_id\":\"new-turn\",\"error\":{\"message\":\"failed\"}}}\n").unwrap();
    drop(writer);
    let mut target = RecoveryTarget {
        id: "01a098c2-0fae-74d2-a80c-45d89e910e79".into(),
        state: ThreadRolloutState::ActiveInProgress,
        writer_locked: false,
        observer: Observer::checkpoint_at(rollout.clone(), checkpoint).unwrap(),
        scan_complete: false,
        existing_queue: 0,
        mounted_by_recovery: false,
        owner_unavailable: false,
        account_mismatch: false,
        auth_rotation_eligible: false,
        dispatched: false,
        completed: false,
        failure: None,
        deadline: Instant::now(),
        execution_deadline_set: false,
        expected_turn_id: None,
        proof_observed_at: None,
    };
    record_target_state_at(&mut target, Instant::now()).unwrap();
    assert!(target.observer.offset - checkpoint <= 16 * 1024 * 1024);
    assert!(!target.completed);
    assert!(target.failure.is_none());
    for _ in 0..4 {
        record_target_state_at(&mut target, Instant::now()).unwrap();
    }
    assert!(target.failure.is_some());
    assert!(!target.completed);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn cold_mount_without_a_visible_window_must_not_enter_ipc_dispatch() {
    let process = WindowProcessIdentity::new(4242, "1726789012:000007").unwrap();
    let mut banner = RecoveryBanner::without_window(process.clone());
    let result = banner
        .ensure_visible_after_owner_with(false, || Ok(RecoveryBanner::without_window(process)));
    assert!(
        result.is_err(),
        "owner proof alone cannot replace a visible panel"
    );
    assert!(!banner.has_visible_panel());
}

#[test]
fn desktop_ipc_startup_failure_keeps_undispatched_checkpoint() {
    let home = std::env::temp_dir().join(format!("codex-ipc-start-error-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let id = "01a098c2-0fae-74d2-a80c-45d89e910e79";
    let rollout = home.join("rollout.jsonl");
    std::fs::write(
        &rollout,
        b"{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\"}}\n",
    )
    .unwrap();
    let mut target = RecoveryTarget {
        id: id.into(),
        state: ThreadRolloutState::ActiveInProgress,
        writer_locked: false,
        observer: Observer::checkpoint(rollout).unwrap(),
        scan_complete: false,
        existing_queue: 0,
        mounted_by_recovery: false,
        owner_unavailable: false,
        account_mismatch: false,
        auth_rotation_eligible: false,
        dispatched: false,
        completed: false,
        failure: None,
        deadline: Instant::now(),
        execution_deadline_set: false,
        expected_turn_id: None,
        proof_observed_at: None,
    };
    mark_pre_dispatch_channel_failure(&mut target, "Desktop IPC unavailable");
    assert!(target.owner_unavailable);
    assert!(!target.dispatched);
    let mut manifest = vec![PendingTarget {
        id: id.into(),
        offset: Some(42),
        awaiting_owner: false,
        captured_restart: true,
        owner_account_id: None,
        auth_rotation: None,
    }];
    finalize_target(
        &mut manifest,
        id,
        target.owner_unavailable,
        target.dispatched,
        Some("account-a"),
        false,
    );
    assert_eq!(manifest[0].offset, Some(42));
    assert!(manifest[0].awaiting_owner);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn sqlite_failure_before_dispatch_keeps_checkpoint_but_uncertain_send_does_not() {
    let home = std::env::temp_dir().join(format!("codex-queue-error-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let id = "01a098c2-0fae-74d2-a80c-45d89e910e79";
    let rollout = home.join("rollout.jsonl");
    std::fs::write(
        &rollout,
        b"{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\"}}\n",
    )
    .unwrap();
    let mut target = RecoveryTarget {
        id: id.into(),
        state: ThreadRolloutState::ActiveInProgress,
        writer_locked: false,
        observer: Observer::checkpoint(rollout).unwrap(),
        scan_complete: false,
        existing_queue: 0,
        mounted_by_recovery: false,
        owner_unavailable: false,
        account_mismatch: false,
        auth_rotation_eligible: false,
        dispatched: false,
        completed: false,
        failure: None,
        deadline: Instant::now(),
        execution_deadline_set: false,
        expected_turn_id: None,
        proof_observed_at: None,
    };
    mark_dispatch_failure(&mut target, "queue SQLite unavailable");
    assert!(target.owner_unavailable);
    assert!(!target.dispatched);
    target.owner_unavailable = false;
    target.dispatched = true;
    mark_dispatch_failure(&mut target, "IPC reply lost");
    assert!(!target.owner_unavailable);
    std::fs::remove_dir_all(home).unwrap();
}

fn undispatched_target(home: &std::path::Path, id: &str) -> RecoveryTarget {
    let rollout = home.join("rollout.jsonl");
    std::fs::write(
        &rollout,
        b"{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\"}}\n",
    )
    .unwrap();
    RecoveryTarget {
        id: id.into(),
        state: ThreadRolloutState::ActiveInProgress,
        writer_locked: false,
        observer: Observer::checkpoint(rollout).unwrap(),
        scan_complete: false,
        existing_queue: 0,
        mounted_by_recovery: false,
        owner_unavailable: false,
        account_mismatch: false,
        auth_rotation_eligible: false,
        dispatched: false,
        completed: false,
        failure: None,
        deadline: Instant::now(),
        execution_deadline_set: false,
        expected_turn_id: None,
        proof_observed_at: None,
    }
}

fn restart_checkpoint(id: &str) -> Vec<PendingTarget> {
    vec![PendingTarget {
        id: id.into(),
        offset: Some(42),
        awaiting_owner: false,
        captured_restart: true,
        owner_account_id: None,
        auth_rotation: None,
    }]
}

#[test]
fn an_absent_router_fails_the_target_without_deferred_retry_intent() {
    let home = std::env::temp_dir().join(format!("codex-ipc-router-absent-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let id = "01a098c2-0fae-74d2-a80c-45d89e910e79";
    let mut target = undispatched_target(&home, id);
    mark_channel_unavailable(
        &mut target,
        &IpcConnectFailure::RouterAbsent("DESKTOP_IPC_ROUTER_ABSENT: no router".into()),
    );
    assert!(
        !target.owner_unavailable,
        "no later attempt can find an owner"
    );
    assert!(!target.dispatched);
    assert_eq!(
        target.failure.as_deref(),
        Some("DESKTOP_IPC_ROUTER_ABSENT: no router")
    );
    let mut manifest = restart_checkpoint(id);
    finalize_recovery_target(&mut manifest, &target, Some("account-a"), false);
    assert!(
        manifest.is_empty(),
        "the deferred worker gets nothing to probe"
    );
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn an_explicitly_claimed_target_keeps_its_entry_when_the_router_is_absent() {
    let home =
        std::env::temp_dir().join(format!("codex-ipc-router-claimed-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let id = "01a098c2-0fae-74d2-a80c-45d89e910e79";
    let mut target = undispatched_target(&home, id);
    mark_channel_unavailable(
        &mut target,
        &IpcConnectFailure::RouterAbsent("DESKTOP_IPC_ROUTER_ABSENT: no router".into()),
    );
    let mut manifest = restart_checkpoint(id);
    finalize_recovery_target(&mut manifest, &target, Some("account-a"), true);
    assert_eq!(
        manifest,
        restart_checkpoint(id),
        "an explicit claim never rewrites the entry"
    );
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_router_that_may_still_start_keeps_the_owner_retry() {
    let home =
        std::env::temp_dir().join(format!("codex-ipc-router-starting-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let id = "01a098c2-0fae-74d2-a80c-45d89e910e79";
    for failure in [
        IpcConnectFailure::NoListener("Codex IPC socket has no listener".into()),
        IpcConnectFailure::Other("Codex Desktop IPC did not become ready within 90s".into()),
    ] {
        let mut target = undispatched_target(&home, id);
        mark_channel_unavailable(&mut target, &failure);
        assert!(target.owner_unavailable, "{failure}");
        let mut manifest = restart_checkpoint(id);
        finalize_recovery_target(&mut manifest, &target, Some("account-a"), false);
        assert!(manifest[0].awaiting_owner, "{failure}");
        assert_eq!(manifest[0].owner_account_id.as_deref(), Some("account-a"));
    }
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn an_unreachable_router_marks_every_waiting_target_by_its_failure() {
    let home = std::env::temp_dir().join(format!("codex-ipc-unreachable-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let id = "01a098c2-0fae-74d2-a80c-45d89e910e79";
    let absent = IpcConnectFailure::RouterAbsent("DESKTOP_IPC_ROUTER_ABSENT no router".into());
    let mut targets = vec![undispatched_target(&home, id)];
    mark_unreachable_targets(&mut targets, &absent, 1 << 20);
    assert_eq!(
        targets[0].failure.as_deref(),
        Some("DESKTOP_IPC_ROUTER_ABSENT no router")
    );
    assert!(!targets[0].owner_unavailable);
    let mut manifest = restart_checkpoint(id);
    finalize_recovery_target(&mut manifest, &targets[0], Some("account-a"), false);
    assert!(manifest.is_empty());

    let starting = IpcConnectFailure::NoListener("Codex IPC socket has no listener".into());
    let mut targets = vec![undispatched_target(&home, id)];
    mark_unreachable_targets(&mut targets, &starting, 1 << 20);
    assert!(targets[0].owner_unavailable);
    std::fs::remove_dir_all(home).unwrap();
}
