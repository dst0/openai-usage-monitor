use super::rollout_file_name::RolloutFileName;
use super::zstd_frame_header::ZstdFrameHeader;
use super::ROLLOUT_ROOTS;
use std::fs::{DirEntry, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// How Codex's rollouts are stored right now: plain and compressed counts
/// and sizes, and what the compressed ones held before compression.
///
/// Collecting it reads directory entries, file sizes and the first bytes of
/// each compressed rollout. It never decodes, locks or changes a rollout,
/// and never follows a symlink below the two roots.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RolloutStorageReport {
    pub plain_files: u64,
    pub plain_bytes: u64,
    pub compressed_files: u64,
    pub compressed_bytes: u64,
    /// Compressed rollouts whose frame header records the original size.
    pub sized_files: u64,
    /// Bytes those rollouts occupy now.
    pub sized_bytes: u64,
    /// Bytes they held before compression.
    pub original_bytes: u64,
    /// Directories, entries and files that could not be read.
    pub unreadable: u64,
}

impl RolloutStorageReport {
    pub fn collect(codex_home: &Path) -> Self {
        let mut report = Self::default();
        for root in ROLLOUT_ROOTS {
            let mut stack = vec![codex_home.join(root)];
            while let Some(directory) = stack.pop() {
                let entries = match std::fs::read_dir(&directory) {
                    Ok(entries) => entries,
                    Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                    Err(_) => {
                        report.unreadable += 1;
                        continue;
                    }
                };
                for entry in entries {
                    let Ok(entry) = entry else {
                        report.unreadable += 1;
                        continue;
                    };
                    match entry.file_type() {
                        Ok(file_type) if file_type.is_dir() => stack.push(entry.path()),
                        Ok(file_type) if file_type.is_file() => report.add(&entry),
                        Ok(_) => {}
                        Err(_) => report.unreadable += 1,
                    }
                }
            }
        }
        report
    }

    fn add(&mut self, entry: &DirEntry) {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return;
        };
        let plain = RolloutFileName::is_plain(name);
        if !plain && !RolloutFileName::is_compressed(name) {
            return;
        }
        let len = match entry.metadata() {
            Ok(metadata) => metadata.len(),
            // Codex replaced or removed the file during the walk.
            Err(err) if err.kind() == io::ErrorKind::NotFound => return,
            Err(_) => {
                self.unreadable += 1;
                return;
            }
        };
        if plain {
            self.plain_files += 1;
            self.plain_bytes += len;
            return;
        }
        self.compressed_files += 1;
        self.compressed_bytes += len;
        match recorded_original_size(&entry.path()) {
            Ok(Some(original)) => {
                self.sized_files += 1;
                self.sized_bytes += len;
                // The header is data, not a measured length: never overflow.
                self.original_bytes = self.original_bytes.saturating_add(original);
            }
            Ok(None) => {}
            Err(_) => self.unreadable += 1,
        }
    }

    /// Lines for `cxi sessions`.
    pub fn render(&self) -> Vec<String> {
        let before = if self.sized_files > 0 {
            format!(" ({} before compression)", human(self.original_bytes))
        } else {
            String::new()
        };
        let mut lines = vec![
            format!(
                "Plain rollouts:      {:>7}  {}",
                self.plain_files,
                human(self.plain_bytes)
            ),
            format!(
                "Compressed rollouts: {:>7}  {}{before}",
                self.compressed_files,
                human(self.compressed_bytes)
            ),
        ];
        if self.original_bytes > self.sized_bytes {
            lines.push(format!(
                "Saved by compression:         {}",
                human(self.original_bytes - self.sized_bytes)
            ));
        }
        let without_size = self.compressed_files.saturating_sub(self.sized_files);
        if without_size > 0 {
            lines.push(format!(
                "Compressed rollouts without a recorded original size: {without_size} (not counted in the saving)"
            ));
        }
        if self.unreadable > 0 {
            lines.push(format!(
                "Unreadable directories or files: {} (the totals are incomplete)",
                self.unreadable
            ));
        }
        lines
    }
}

/// The original size a compressed rollout's first frame records. The open
/// never follows a symlink and never waits on a file that is not regular.
fn recorded_original_size(path: &Path) -> io::Result<Option<u64>> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    ZstdFrameHeader::read_content_size(&mut file)
}

/// Bytes in the largest binary unit that keeps the value at least 1.
pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
#[path = "rollout_storage_report.test.rs"]
mod tests;
