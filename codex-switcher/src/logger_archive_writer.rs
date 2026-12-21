use crate::distribution::MonitorLogIoService;
use std::fs::File;
use std::io;

/// Writes one rotated log into its archive. A stream that fails, or that
/// carries no bytes, leaves no archive behind: a partial archive would count
/// against retention, list as an archive, and fail the install-time
/// historical redaction as corrupt Brotli.
pub struct ArchiveWriter;

impl ArchiveWriter {
    /// Returns the log bytes read and the archive's size, or `None` for an
    /// empty log. `compress` streams `source` into the archive file it gets.
    pub fn write_or_remove(
        archive_dir: &File,
        name: &str,
        source: &mut File,
        compress: impl FnOnce(&mut File, File) -> io::Result<(File, u64)>,
    ) -> io::Result<Option<(u64, u64)>> {
        let archive = MonitorLogIoService::create_archive_file(archive_dir, name)?;
        let written = compress(source, archive).and_then(|(archive, original)| {
            archive.sync_all()?;
            Ok((original, archive.metadata()?.len()))
        });
        match written {
            Ok((original, compressed)) if original > 0 => Ok(Some((original, compressed))),
            other => {
                let _ = MonitorLogIoService::remove_child(archive_dir, name, false);
                other.map(|_| None)
            }
        }
    }
}

#[cfg(test)]
#[path = "logger_archive_writer.test.rs"]
mod tests;
