use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The newest complete records of a rollout, read once into one buffer.
///
/// The daemon's watchdog reads up to 30 of these every 2 seconds, so the
/// tail is read into a buffer of exactly its size and its lines are
/// borrowed from it rather than copied. Every way the tail cannot be trusted
/// yields an empty tail, which classifies as unknown.
pub struct RolloutTail {
    text: String,
}

impl RolloutTail {
    /// Reads at most the last `max_bytes` of `path`. It checks the byte before
    /// the seek point, drops only a partial first record (as bytes, before
    /// strict UTF-8 decoding), and requires a newline-terminated final record,
    /// because one without its newline may still be in the middle of a write.
    pub fn read(path: &Path, max_bytes: u64) -> Self {
        Self {
            text: read_complete_records(path, max_bytes).unwrap_or_default(),
        }
    }

    /// The tail's non-blank records, trimmed, oldest first.
    pub fn lines(&self) -> Vec<&str> {
        self.text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    }
}

fn read_complete_records(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let seek_pos = len.saturating_sub(max_bytes);
    let begins_at_record = if seek_pos == 0 {
        true
    } else {
        let mut preceding = [0u8; 1];
        file.seek(SeekFrom::Start(seek_pos - 1)).ok()?;
        file.read_exact(&mut preceding).ok()?;
        preceding[0] == b'\n'
    };
    file.seek(SeekFrom::Start(seek_pos)).ok()?;
    let expected = len - seek_pos;
    let mut buf = Vec::with_capacity(usize::try_from(expected).ok()?);
    file.take(expected).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 != expected || buf.last() != Some(&b'\n') {
        return None;
    }
    // Replacement characters can turn a malformed latest event into an
    // unfamiliar but parseable payload and expose an older task_started.
    // A seek into an old record may also split a UTF-8 code point. Discard
    // that fragment as bytes; only complete records need to decode strictly.
    if !begins_at_record {
        let fragment_end = buf.iter().position(|byte| *byte == b'\n')?;
        buf.drain(..=fragment_end);
    }
    String::from_utf8(buf).ok()
}

#[cfg(test)]
#[path = "rollout_tail.test.rs"]
mod tests;
