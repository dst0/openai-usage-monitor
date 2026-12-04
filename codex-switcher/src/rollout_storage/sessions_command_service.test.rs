use super::SessionsCommandService;
use crate::rollout_storage::rollout_storage_report::RolloutStorageReport;
use crate::rollout_storage::test_rollout_home::{compressed_fixture, write_under, TestRolloutHome};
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
    let mut entries: Vec<String> = std::fs::read_dir(home.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    entries.sort();
    assert_eq!(entries, ["archived_sessions", "sessions"]);
}
