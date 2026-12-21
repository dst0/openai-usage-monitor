use super::rollout_tail::RolloutTail;
use super::ThreadRolloutState;
use crate::rollout_storage::thread_rollout_location::ThreadRolloutLocation;
use crate::rollout_storage::thread_rollout_locator::ThreadRolloutLocator;

/// A quota failure is eligible for an automatic reset only briefly after it
/// happened. Older failed turns may have been intentionally abandoned and
/// must never spend a reset credit.
pub const RECENT_QUOTA_WINDOW_SECS: i64 = 4 * 3600;

/// The thread's plain rollout, the only form the Monitor reads. A rollout
/// Codex has compressed is reported as absent, so its thread has no readable
/// state and is never a recovery target.
pub fn find_thread_rollout_path(
    codex_home: &std::path::Path,
    thread_id: &str,
) -> Option<std::path::PathBuf> {
    match ThreadRolloutLocator::locate(codex_home, thread_id) {
        ThreadRolloutLocation::Plain(path) => Some(path),
        ThreadRolloutLocation::Compressed | ThreadRolloutLocation::Missing => None,
    }
}

/// The first tail read: enough for almost every task's latest turn.
const SHORT_TAIL_BYTES: u64 = 128 * 1024;
/// Read only when the short tail holds no record that decides the state.
const EXTENDED_TAIL_BYTES: u64 = 512 * 1024;

/// The tail that decides the thread's state: the short tail, or, when it
/// holds only records the classifier skips, the extended one. The short
/// tail is dropped before the extended read, so only one is held at a time.
pub(crate) fn read_deciding_tail(path: &std::path::Path) -> RolloutTail {
    let short = RolloutTail::read(path, SHORT_TAIL_BYTES);
    if inspect_thread_rollout_state_from_lines(&short.lines()) != ThreadRolloutState::Unknown {
        return short;
    }
    drop(short);
    RolloutTail::read(path, EXTENDED_TAIL_BYTES)
}

/// Fails closed: any non-null, non-blank value counts as a final message, so
/// an unfamiliar payload shape is never treated as unfinished work.
fn has_final_agent_message(payload: Option<&serde_json::Value>) -> bool {
    match payload.and_then(|p| p.get("last_agent_message")) {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::String(message)) => !message.trim().is_empty(),
        Some(_) => true,
    }
}

/// Inspects lines from the end of a rollout to determine the state of the latest turn.
pub fn inspect_thread_rollout_state_from_lines<S: AsRef<str>>(lines: &[S]) -> ThreadRolloutState {
    for line in lines.iter().rev() {
        let val = match serde_json::from_str::<serde_json::Value>(line.as_ref()) {
            Ok(v) => v,
            Err(_) => return ThreadRolloutState::Unknown,
        };

        let payload = val.get("payload");
        let payload_type = payload.and_then(|p| p.get("type")).and_then(|t| t.as_str());
        let val_type = val.get("type").and_then(|t| t.as_str());

        // Skip post-turn completion metadata and telemetry events
        if matches!(
            payload_type,
            Some("item_completed") | Some("thread_settings_applied") | Some("token_count")
        ) || matches!(
            val_type,
            Some("token_usage_record") | Some("inter_agent_communication_metadata")
        ) {
            continue;
        }

        if payload_type == Some("task_complete") {
            if let Some(err) = payload.and_then(|p| p.get("error")) {
                if !err.is_null() {
                    let err_str = err.to_string().to_lowercase();
                    if err_str.contains("usage_limit_exceeded")
                        || err_str.contains("workspace_owner_credits_depleted")
                        || err_str.contains("out of credits")
                        || err_str.contains("credits")
                        || err_str.contains("limit")
                        || err_str.contains("quota")
                    {
                        return ThreadRolloutState::InterruptedByQuota;
                    }
                    // An auth/transport outage also closes the turn with an
                    // error. Without a final agent message the work is
                    // unfinished, not completed.
                    if !has_final_agent_message(payload) {
                        return ThreadRolloutState::InterruptedByError;
                    }
                    return ThreadRolloutState::CleanCompleted;
                }
            }
            return ThreadRolloutState::CleanCompleted;
        }

        if payload_type == Some("turn_aborted") {
            return ThreadRolloutState::TurnAborted;
        }

        if matches!(
            payload_type,
            Some("task_started")
                | Some("user_message")
                | Some("agent_message")
                | Some("message")
                | Some("reasoning")
                | Some("custom_tool_call")
                | Some("custom_tool_call_output")
                | Some("function_call")
                | Some("function_call_output")
                | Some("web_search")
                | Some("file_change")
        ) {
            return ThreadRolloutState::ActiveInProgress;
        }
    }

    ThreadRolloutState::Unknown
}

/// Inspects the rollout log of a thread to determine its current state.
pub fn inspect_thread_rollout_state(
    codex_home: &std::path::Path,
    thread_id: &str,
) -> ThreadRolloutState {
    match find_thread_rollout_path(codex_home, thread_id) {
        Some(path) => inspect_thread_rollout_state_from_lines(&read_deciding_tail(&path).lines()),
        None => ThreadRolloutState::Unknown,
    }
}

#[cfg(test)]
#[path = "thread_rollout_inspector.test.rs"]
mod tests;
