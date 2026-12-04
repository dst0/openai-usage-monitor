use std::path::PathBuf;

/// Where a thread's rollout is right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadRolloutLocation {
    /// A plain `.jsonl` the Monitor can read by byte offset.
    Plain(PathBuf),
    /// Only the `.jsonl.zst` form exists. Codex compresses a rollout that has
    /// not changed for about a week, so the thread is idle; the Monitor never
    /// decodes it.
    Compressed,
    /// No rollout was found.
    Missing,
}
