use super::{human, recorded_original_size, RolloutStorageReport};
use crate::rollout_storage::test_rollout_home::{compressed_fixture, TestRolloutHome};

fn rollout(n: u32) -> String {
    TestRolloutHome::rollout_name(&TestRolloutHome::thread_id(n))
}

fn compressed(n: u32) -> String {
    format!("{}.zst", rollout(n))
}

#[test]
fn counts_plain_and_compressed_rollouts_in_both_roots() {
    let home = TestRolloutHome::new("report-count");
    home.write("sessions/2026/01/02", &rollout(1), &[b'x'; 300]);
    home.write("archived_sessions", &rollout(2), &[b'x'; 200]);
    // 9 header bytes + 91 = 100 bytes on disk, 4,000 before compression.
    home.write(
        "sessions/2026/01/03",
        &compressed(3),
        &compressed_fixture(4_000, 91),
    );
    home.write(
        "archived_sessions",
        &compressed(4),
        &compressed_fixture(1_000, 41),
    );

    let report = RolloutStorageReport::collect(home.path());

    assert_eq!(
        report,
        RolloutStorageReport {
            plain_files: 2,
            plain_bytes: 500,
            compressed_files: 2,
            compressed_bytes: 150,
            sized_files: 2,
            sized_bytes: 150,
            original_bytes: 5_000,
            unreadable: 0,
        }
    );
    assert_eq!(
        report.render(),
        vec![
            "Plain rollouts:            2  500 B",
            "Compressed rollouts:       2  150 B (4.9 KiB before compression)",
            "Saved by compression:         4.7 KiB",
        ]
    );
}

#[test]
fn files_that_are_not_canonical_rollouts_are_ignored() {
    let home = TestRolloutHome::new("report-foreign");
    let day = "sessions/2026/01/02";
    home.write(day, "notes.jsonl", b"x");
    home.write(day, "turn-settings.sqlite", b"x");
    home.write(day, ".DS_Store", b"x");
    home.write(
        day,
        &format!(".{}.cxi-0123456789abcdef.tmp", compressed(1)),
        b"x",
    );
    home.write(
        day,
        &format!("{}.zst", compressed(2)),
        &compressed_fixture(9, 1),
    );
    // Outside the two roots.
    home.write("logs", &rollout(3), b"x");
    home.write("", &compressed(4), &compressed_fixture(9, 1));

    assert_eq!(
        RolloutStorageReport::collect(home.path()),
        RolloutStorageReport::default()
    );
}

#[test]
fn symlinks_below_the_roots_are_neither_followed_nor_counted() {
    let home = TestRolloutHome::new("report-symlink");
    let outside = home.write("elsewhere/dir", &rollout(1), &[b'x'; 10]);
    let target = home.write("elsewhere", &compressed(2), &compressed_fixture(500, 11));
    let day = home.path().join("sessions/2026/01/02");
    std::fs::create_dir_all(&day).unwrap();
    std::os::unix::fs::symlink(outside.parent().unwrap(), day.join("linked-dir")).unwrap();
    std::os::unix::fs::symlink(&outside, day.join(rollout(1))).unwrap();
    std::os::unix::fs::symlink(&target, day.join(compressed(2))).unwrap();

    assert_eq!(
        RolloutStorageReport::collect(home.path()),
        RolloutStorageReport::default()
    );
}

#[test]
fn compressed_rollouts_without_a_readable_size_are_counted_but_not_in_the_saving() {
    let home = TestRolloutHome::new("report-unsized");
    let day = "sessions/2026/01/02";
    home.write(day, &compressed(1), &compressed_fixture(10_240, 1_015));
    // A streamed frame records no size; the others are cut short, empty, or
    // not zstd at all (a partially written or corrupt file).
    home.write(
        day,
        &compressed(2),
        &[0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x58, 1, 2],
    );
    home.write(day, &compressed(3), &[0x28, 0xB5, 0x2F, 0xFD, 0xA0, 0x06]);
    home.write(day, &compressed(4), b"");
    home.write(day, &compressed(5), b"{\"type\":\"session_meta\"}\n");

    let report = RolloutStorageReport::collect(home.path());

    assert_eq!(report.compressed_files, 5);
    assert_eq!(report.compressed_bytes, 1_024 + 8 + 6 + 24);
    assert_eq!(
        (
            report.sized_files,
            report.sized_bytes,
            report.original_bytes
        ),
        (1, 1_024, 10_240)
    );
    assert_eq!(report.unreadable, 0);
    assert_eq!(
        report.render(),
        vec![
            "Plain rollouts:            0  0 B",
            "Compressed rollouts:       5  1.0 KiB (10.0 KiB before compression)",
            "Saved by compression:         9.0 KiB",
            "Compressed rollouts without a recorded original size: 4 (not counted in the saving)",
        ]
    );
}

#[test]
fn an_incompressible_or_absurd_recorded_size_never_reports_a_negative_or_wrapped_saving() {
    let home = TestRolloutHome::new("report-extremes");
    let day = "sessions/2026/01/02";
    // Recorded size smaller than the file itself.
    home.write(day, &compressed(1), &compressed_fixture(10, 91));
    let report = RolloutStorageReport::collect(home.path());
    assert_eq!((report.sized_bytes, report.original_bytes), (100, 10));
    assert_eq!(
        report.render(),
        vec![
            "Plain rollouts:            0  0 B",
            "Compressed rollouts:       1  100 B (10 B before compression)",
        ]
    );

    // Two headers that each claim the largest eight-byte size.
    let huge = [
        0x28, 0xB5, 0x2F, 0xFD, 0xE0, 255, 255, 255, 255, 255, 255, 255, 255,
    ];
    home.write(day, &compressed(2), &huge);
    home.write(day, &compressed(3), &huge);
    let report = RolloutStorageReport::collect(home.path());
    assert_eq!(report.sized_files, 3);
    assert_eq!(report.original_bytes, u64::MAX);
}

#[test]
fn an_unreadable_directory_is_reported_instead_of_silently_undercounting() {
    use std::os::unix::fs::PermissionsExt;
    let home = TestRolloutHome::new("report-unreadable");
    home.write("sessions/2026/01/02", &rollout(1), &[b'x'; 7]);
    let locked = home.write("sessions/2026/01/03", &rollout(2), &[b'x'; 7]);
    let locked_dir = locked.parent().unwrap();
    std::fs::set_permissions(locked_dir, std::fs::Permissions::from_mode(0o000)).unwrap();

    let report = RolloutStorageReport::collect(home.path());

    std::fs::set_permissions(locked_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!((report.plain_files, report.plain_bytes), (1, 7));
    assert_eq!(report.unreadable, 1);
    assert_eq!(
        report.render().last().map(String::as_str),
        Some("Unreadable directories or files: 1 (the totals are incomplete)")
    );
}

#[test]
fn a_compressed_rollout_that_cannot_be_opened_is_counted_and_reported() {
    use std::os::unix::fs::PermissionsExt;
    let home = TestRolloutHome::new("report-unreadable-file");
    let locked = home.write(
        "sessions/2026/01/02",
        &compressed(1),
        &compressed_fixture(900, 21),
    );
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

    let report = RolloutStorageReport::collect(home.path());

    // Its size comes from the directory entry; only the header is unread.
    assert_eq!((report.compressed_files, report.compressed_bytes), (1, 30));
    assert_eq!((report.sized_files, report.original_bytes), (0, 0));
    assert_eq!(report.unreadable, 1);
}

#[test]
fn a_header_is_never_read_through_a_symlink_or_from_a_pipe() {
    let home = TestRolloutHome::new("report-nofollow");
    let real = home.write("elsewhere", &compressed(1), &compressed_fixture(900, 21));
    assert_eq!(recorded_original_size(&real).unwrap(), Some(900));

    // A file swapped for a symlink after the walk classified it.
    let link = home.path().join("link.jsonl.zst");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(recorded_original_size(&link).is_err());

    // A FIFO with no writer is opened without waiting and yields no header.
    let fifo = home.path().join("fifo.jsonl.zst");
    let c_path = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    assert_eq!(recorded_original_size(&fifo).unwrap(), None);
}

#[test]
fn a_home_without_rollouts_is_an_empty_report() {
    let home = TestRolloutHome::new("report-empty");
    let report = RolloutStorageReport::collect(&home.path().join("absent"));
    assert_eq!(report, RolloutStorageReport::default());
    assert_eq!(
        report.render(),
        vec![
            "Plain rollouts:            0  0 B",
            "Compressed rollouts:       0  0 B",
        ]
    );
}

#[test]
fn human_sizes_use_binary_units() {
    assert_eq!(human(0), "0 B");
    assert_eq!(human(1023), "1023 B");
    assert_eq!(human(1024), "1.0 KiB");
    assert_eq!(human(1536), "1.5 KiB");
    assert_eq!(human(1024 * 1024 - 1), "1024.0 KiB");
    assert_eq!(human(3 * 1024 * 1024 + 512 * 1024), "3.5 MiB");
    assert_eq!(human(5 * 1024 * 1024 * 1024), "5.0 GiB");
    assert_eq!(human(u64::MAX), "16777216.0 TiB");
}
