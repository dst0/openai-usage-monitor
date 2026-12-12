use super::{
    ipc_connect_failure::IpcConnectFailure,
    recovery_target::{record_target_state_with_budget, RecoveryTarget},
};

/// No IPC request was sent. Retain the original checkpoint for a later
/// owner-verified attempt.
pub(super) fn mark_pre_dispatch_channel_failure(target: &mut RecoveryTarget, error: &str) {
    target.owner_unavailable = true;
    target.failure = Some(error.to_owned());
}

/// Recovery could not reach Desktop's IPC router. Every target that still
/// waits for a dispatch (its checkpoint interval not fully read, or no turn
/// started since) is marked by `mark_channel_unavailable`; a target already
/// completed or started on its own keeps its own outcome.
pub(super) fn mark_unreachable_targets(
    targets: &mut [RecoveryTarget],
    failure: &IpcConnectFailure,
    per_target_budget: u64,
) {
    for target in targets {
        if record_target_state_with_budget(target, per_target_budget).is_err()
            || !target.scan_complete
            || (!target.completed && !target.observer.evidence.started)
        {
            mark_channel_unavailable(target, failure);
        }
    }
}

/// Desktop's IPC router could not be reached, so no request was sent. A
/// Desktop build without a router can never answer a later attempt either:
/// such a target fails without deferred retry intent, so the deferred worker
/// does not probe it every 15 seconds until its eligibility window ends.
pub(super) fn mark_channel_unavailable(target: &mut RecoveryTarget, failure: &IpcConnectFailure) {
    match failure {
        IpcConnectFailure::RouterAbsent(reason) => target.failure = Some(reason.clone()),
        IpcConnectFailure::NoListener(_) | IpcConnectFailure::Other(_) => {
            mark_pre_dispatch_channel_failure(target, &failure.to_string())
        }
    }
}

pub(super) fn mark_dispatch_failure(target: &mut RecoveryTarget, error: &str) {
    if !target.dispatched && !target.account_mismatch {
        // SQLite/queue checks and owner resolution are all before the IPC
        // send. Keep the checkpoint, but never retry an uncertain send.
        target.owner_unavailable = true;
    }
    target.failure = Some(error.to_owned());
}
