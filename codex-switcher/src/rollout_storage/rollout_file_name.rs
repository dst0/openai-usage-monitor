use std::path::{Path, PathBuf};

/// Suffix Codex appends to a rollout's plain name for its compressed form.
const COMPRESSED_SUFFIX: &str = ".zst";
const PLAIN_SUFFIX: &str = ".jsonl";
const PREFIX: &str = "rollout-";
/// `YYYY-MM-DDThh-mm-ss`, as Codex renders rollout timestamps.
const TIMESTAMP_LEN: usize = 19;

/// Names of Codex rollout files.
///
/// A canonical plain basename is
/// `rollout-<timestamp>-<thread id>[_<rollout id>].jsonl`; reverted threads
/// append the second ID. The compressed form adds `.zst` to that name.
pub struct RolloutFileName;

impl RolloutFileName {
    /// Whether `name` is a canonical plain rollout basename. Compressed
    /// names, temporary files and anything else are not.
    pub fn is_plain(name: &str) -> bool {
        let Some(core) = name
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.strip_suffix(PLAIN_SUFFIX))
        else {
            return false;
        };
        let (Some(timestamp), Some(separator), Some(ids)) = (
            core.get(..TIMESTAMP_LEN),
            core.get(TIMESTAMP_LEN..TIMESTAMP_LEN + 1),
            core.get(TIMESTAMP_LEN + 1..),
        ) else {
            return false;
        };
        let (thread_id, rollout_id) = ids.split_once('_').unwrap_or((ids, ids));
        Self::is_timestamp(timestamp)
            && separator == "-"
            && crate::switcher::is_valid_thread_id(thread_id)
            && crate::switcher::is_valid_thread_id(rollout_id)
    }

    /// Whether `name` is a canonical rollout basename in its compressed form.
    pub fn is_compressed(name: &str) -> bool {
        name.strip_suffix(COMPRESSED_SUFFIX)
            .is_some_and(Self::is_plain)
    }

    /// The compressed sibling Codex reads when the plain file is absent.
    pub fn compressed_path(plain: &Path) -> PathBuf {
        let mut name = plain.as_os_str().to_os_string();
        name.push(COMPRESSED_SUFFIX);
        PathBuf::from(name)
    }

    /// The plain path beside a `.jsonl.zst` path, or `None` when `path` does
    /// not end in that suffix. Only the suffix is checked: the thread index
    /// supplies the path, so its basename need not be canonical.
    pub fn plain_sibling(path: &Path) -> Option<PathBuf> {
        let plain = path.to_str()?.strip_suffix(COMPRESSED_SUFFIX)?;
        plain.ends_with(PLAIN_SUFFIX).then(|| PathBuf::from(plain))
    }

    fn is_timestamp(text: &str) -> bool {
        text.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 | 13 | 16 => byte == b'-',
            10 => byte == b'T',
            _ => byte.is_ascii_digit(),
        })
    }
}

#[cfg(test)]
#[path = "rollout_file_name.test.rs"]
mod tests;
