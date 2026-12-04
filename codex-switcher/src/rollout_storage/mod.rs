//! How Codex stores session rollouts, and what the Monitor may assume.
//!
//! Codex keeps one `rollout-*.jsonl` per thread under `sessions/` and
//! `archived_sessions/`. Its own worker replaces a rollout that has not
//! changed for about a week with a zstd frame named `<rollout>.jsonl.zst`,
//! and a thread that continues is written as a plain file again. The thread
//! index (`state_5.sqlite`) keeps naming the plain path for unarchived
//! threads (observed with Codex 0.173 in ChatGPT 26.1123).
//!
//! The Monitor never compresses, restores or decodes a rollout. A compressed
//! rollout has no bytes to read by offset, so recovery treats its thread as
//! having no readable rollout, and `cxi sessions` only reports sizes.

pub mod compressed_resume_guard;
pub mod rollout_file_name;
pub mod rollout_storage_report;
pub mod sessions_command_service;
#[cfg(test)]
pub mod test_rollout_home;
pub mod thread_rollout_location;
pub mod thread_rollout_locator;
pub mod zstd_frame_header;

/// Codex keeps rollouts in these two roots of its home.
pub const ROLLOUT_ROOTS: [&str; 2] = ["archived_sessions", "sessions"];
