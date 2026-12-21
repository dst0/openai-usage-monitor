use super::ArchiveWriter;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;

fn directories(label: &str) -> (PathBuf, File, File) {
    let root = std::env::temp_dir().join(format!(
        "codex-archive-writer-{label}-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    fs::create_dir_all(root.join("archive")).unwrap();
    fs::write(root.join("switcher.log"), b"line\n").unwrap();
    let archive_dir = File::open(root.join("archive")).unwrap();
    let source = File::open(root.join("switcher.log")).unwrap();
    (root, archive_dir, source)
}

#[test]
fn a_failed_stream_leaves_no_partial_archive() {
    let (root, archive_dir, mut source) = directories("failed");
    let result = ArchiveWriter::write_or_remove(
        &archive_dir,
        "switcher-20261221-000000.log.br",
        &mut source,
        |_, mut archive| {
            archive.write_all(b"partial brotli")?;
            Err(io::Error::other("compressor failed"))
        },
    );
    assert_eq!(result.unwrap_err().to_string(), "compressor failed");
    assert_eq!(fs::read_dir(root.join("archive")).unwrap().count(), 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_empty_stream_leaves_no_archive() {
    let (root, archive_dir, mut source) = directories("empty");
    let result = ArchiveWriter::write_or_remove(
        &archive_dir,
        "switcher-20261221-000000.log.br",
        &mut source,
        |_, archive| Ok((archive, 0)),
    );
    assert_eq!(result.unwrap(), None);
    assert_eq!(fs::read_dir(root.join("archive")).unwrap().count(), 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_written_stream_reports_both_sizes_and_keeps_the_archive() {
    let (root, archive_dir, mut source) = directories("written");
    let result = ArchiveWriter::write_or_remove(
        &archive_dir,
        "switcher-20261221-000000.log.br",
        &mut source,
        |input, mut archive| {
            let copied = io::copy(input, &mut archive)?;
            Ok((archive, copied))
        },
    );
    assert_eq!(result.unwrap(), Some((5, 5)));
    assert_eq!(
        fs::read(root.join("archive/switcher-20261221-000000.log.br")).unwrap(),
        b"line\n"
    );
    fs::remove_dir_all(root).unwrap();
}
