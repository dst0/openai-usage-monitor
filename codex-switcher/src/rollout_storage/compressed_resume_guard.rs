use super::thread_rollout_location::ThreadRolloutLocation;
use super::thread_rollout_locator::ThreadRolloutLocator;
use std::path::Path;

/// Stops an explicit `cxi resume <id>` for a thread whose rollout is stored
/// compressed, before Desktop is launched or anything is dispatched.
///
/// Recovery proves a resumed turn from the rollout's bytes after a
/// checkpoint offset. A compressed rollout has no such bytes, so the old path
/// could start ChatGPT and then fail with "Unknown rollout state".
pub struct CompressedResumeGuard;

impl CompressedResumeGuard {
    /// Why `thread_id` cannot be resumed, when its rollout is compressed.
    /// `None` lets resume go on; it rejects malformed IDs itself.
    pub fn refusal(codex_home: &Path, thread_id: &str) -> Option<String> {
        if !crate::switcher::is_valid_thread_id(thread_id) {
            return None;
        }
        match ThreadRolloutLocator::locate(codex_home, thread_id) {
            ThreadRolloutLocation::Compressed => Some(format!(
                "Thread {thread_id} is stored compressed (.jsonl.zst): Codex compresses a \
                 rollout that has not changed for about a week, and the Monitor does not read \
                 compressed rollouts, so it cannot check the last turn and has sent nothing. \
                 Open the task in Codex to continue it: codex://threads/{thread_id}"
            )),
            ThreadRolloutLocation::Plain(_) | ThreadRolloutLocation::Missing => None,
        }
    }
}

#[cfg(test)]
#[path = "compressed_resume_guard.test.rs"]
mod tests;
