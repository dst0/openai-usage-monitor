use super::rollout_file_name::RolloutFileName;
use super::thread_rollout_location::ThreadRolloutLocation;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

/// Finds a thread's rollout from the thread index, then from `sessions/`.
///
/// The index path decides when it, or the compressed file beside it, exists:
/// the directory walk runs only when neither does. Codex leaves the plain
/// path in the index after it compresses a rollout, so without that rule
/// every lookup of an idle thread walked the whole `sessions/` tree. The walk
/// takes only the thread's own files (`RolloutFileName::belongs_to`), never
/// one whose name merely contains the thread ID, and follows no symlink.
pub struct ThreadRolloutLocator;

impl ThreadRolloutLocator {
    pub fn locate(codex_home: &Path, thread_id: &str) -> ThreadRolloutLocation {
        if let Some(indexed) = indexed_rollout_path(codex_home, thread_id) {
            let location = Self::classify_indexed(&indexed);
            if location != ThreadRolloutLocation::Missing {
                return location;
            }
        }
        Self::scan_sessions(&codex_home.join("sessions"), thread_id)
    }

    /// Classifies the path the index names. The plain file is the one the
    /// Monitor can read, so it wins when both forms exist.
    fn classify_indexed(indexed: &Path) -> ThreadRolloutLocation {
        let (plain, compressed) = match RolloutFileName::plain_sibling(indexed) {
            Some(plain) => (plain, indexed.to_path_buf()),
            None => (
                indexed.to_path_buf(),
                RolloutFileName::compressed_path(indexed),
            ),
        };
        if plain.exists() {
            ThreadRolloutLocation::Plain(plain)
        } else if compressed.is_file() {
            ThreadRolloutLocation::Compressed
        } else {
            ThreadRolloutLocation::Missing
        }
    }

    /// The thread's newest plain rollout under `sessions_dir` if it has one,
    /// else whether it has a compressed one.
    fn scan_sessions(sessions_dir: &Path, thread_id: &str) -> ThreadRolloutLocation {
        let mut plain = Vec::new();
        let mut compressed = Vec::new();
        collect_rollouts(sessions_dir, thread_id, &mut plain, &mut compressed);
        match newest(plain) {
            Some(path) => ThreadRolloutLocation::Plain(path),
            None if compressed.is_empty() => ThreadRolloutLocation::Missing,
            None => ThreadRolloutLocation::Compressed,
        }
    }
}

/// The `rollout_path` the thread index records, if it records one.
fn indexed_rollout_path(codex_home: &Path, thread_id: &str) -> Option<PathBuf> {
    let state_sqlite = codex_home.join("state_5.sqlite");
    if !state_sqlite.exists() {
        return None;
    }
    let query = format!("SELECT rollout_path FROM threads WHERE id = '{thread_id}' LIMIT 1;");
    // Read-only, so a lookup can never create or change the index, and
    // without `~/.sqliterc`, whose output settings would garble the path.
    let output = Command::new("/usr/bin/sqlite3")
        .args(["-init", "/dev/null", "-readonly", "-cmd", ".timeout 3000"])
        .arg(state_sqlite.to_str().unwrap_or(""))
        .arg(&query)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

fn collect_rollouts(
    directory: &Path,
    thread_id: &str,
    plain: &mut Vec<PathBuf>,
    compressed: &mut Vec<PathBuf>,
) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        // The entry's own type: a symlink is neither followed nor taken.
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_rollouts(&entry.path(), thread_id, plain, compressed);
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !file_type.is_file() || !RolloutFileName::belongs_to(name, thread_id) {
            continue;
        }
        if name.ends_with(".zst") {
            compressed.push(entry.path());
        } else {
            plain.push(entry.path());
        }
    }
}

/// The most recently modified path; the first one found wins a tie.
fn newest(mut paths: Vec<PathBuf>) -> Option<PathBuf> {
    paths.sort_by_cached_key(|path| {
        std::cmp::Reverse(
            path.metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH),
        )
    });
    paths.into_iter().next()
}

#[cfg(test)]
#[path = "thread_rollout_locator.test.rs"]
mod tests;
