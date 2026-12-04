use super::SessionsCommandService;
use crate::rollout_storage::rollout_storage_report::RolloutStorageReport;
use crate::rollout_storage::test_rollout_home::{
    compressed_fixture, entry_names, write_under, TestRolloutHome,
};
use crate::storage::test_codex_home::TestCodexHome;

#[test]
fn status_reports_the_resolved_codex_home_and_changes_nothing() {
    let home = TestCodexHome::new("sessions-status");
    let thread = TestRolloutHome::thread_id(1);
    let name = TestRolloutHome::rollout_name(&thread);
    let plain = write_under(home.path(), "sessions/2026/01/02", &name, b"{}\n");
    let compressed = write_under(
        home.path(),
        "archived_sessions",
        &format!("{name}.zst"),
        &compressed_fixture(900, 21),
    );
    let before = (
        std::fs::read(&plain).unwrap(),
        std::fs::read(&compressed).unwrap(),
    );

    SessionsCommandService::status().expect("status must succeed");

    // The command printed the report of this home, whose files are intact.
    let report = RolloutStorageReport::collect(&crate::storage::codex_home());
    assert_eq!((report.plain_files, report.compressed_files), (1, 1));
    assert_eq!(report.original_bytes, 900);
    assert_eq!(
        (
            std::fs::read(&plain).unwrap(),
            std::fs::read(&compressed).unwrap()
        ),
        before
    );
    assert_eq!(entry_names(home.path()), ["archived_sessions", "sessions"]);
}

#[test]
fn the_printed_lines_are_the_report_of_the_given_home() {
    let home = TestRolloutHome::new("sessions-lines");
    let name = TestRolloutHome::rollout_name(&TestRolloutHome::thread_id(2));
    home.write("sessions/2026/01/02", &name, &[b'x'; 2_048]);
    home.write(
        "archived_sessions",
        &format!("{name}.zst"),
        &compressed_fixture(4_096, 1_015),
    );

    assert_eq!(
        SessionsCommandService::lines(home.path()),
        [
            "Plain rollouts:            1  2.0 KiB",
            "Compressed rollouts:       1  1.0 KiB (4.0 KiB before compression)",
            "Saved by compression:         3.0 KiB",
        ]
    );
    // Another home is another report: the path decides, not process state.
    assert_eq!(
        SessionsCommandService::lines(&home.path().join("absent")),
        [
            "Plain rollouts:            0  0 B",
            "Compressed rollouts:       0  0 B",
        ]
    );
}
