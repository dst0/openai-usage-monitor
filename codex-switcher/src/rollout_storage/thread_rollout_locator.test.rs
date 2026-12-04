use super::ThreadRolloutLocator;
use crate::rollout_storage::rollout_file_name::RolloutFileName;
use crate::rollout_storage::test_rollout_home::{entry_names, TestRolloutHome};
use crate::rollout_storage::thread_rollout_location::ThreadRolloutLocation;
use crate::switcher::{find_thread_rollout_path, inspect_thread_rollout_state, ThreadRolloutState};
use std::path::PathBuf;
use std::time::Duration;

const DAY_DIR: &str = "sessions/2026/01/02";
const ACTIVE_TURN: &[u8] =
    b"{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"go\"}}\n";

/// A home whose index names the plain rollout path of thread `n`, with
/// nothing on disk yet.
fn indexed_home(label: &str, n: u32) -> (TestRolloutHome, String, PathBuf) {
    let home = TestRolloutHome::new(label);
    let thread = TestRolloutHome::thread_id(n);
    let plain = home
        .path()
        .join(DAY_DIR)
        .join(TestRolloutHome::rollout_name(&thread));
    home.index_threads(&[(&thread, &plain)]);
    (home, thread, plain)
}

fn write_compressed_sibling(home: &TestRolloutHome, thread: &str) -> PathBuf {
    let name = format!("{}.zst", TestRolloutHome::rollout_name(thread));
    home.write(DAY_DIR, &name, b"\x28\xb5\x2f\xfd frame")
}

/// Another thread's reverted rollout: its name ends with this thread's ID.
fn write_foreign_rollout_naming(home: &TestRolloutHome, thread: &str) -> PathBuf {
    let other = TestRolloutHome::thread_id(0xdead);
    let name = format!("rollout-2026-03-04T05-06-07-{other}_{thread}.jsonl");
    home.write("sessions/2026/03/04", &name, ACTIVE_TURN)
}

#[test]
fn the_indexed_plain_rollout_is_returned() {
    let (home, thread, plain) = indexed_home("locate-plain", 1);
    home.write(
        DAY_DIR,
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    // The index decides, not the walk, which would prefer this newer file
    // of the same thread.
    let newer = home.write(
        "sessions/2026/02/02",
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    TestRolloutHome::set_age(&plain, Duration::from_secs(7200));
    TestRolloutHome::set_age(&newer, Duration::from_secs(60));
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(plain.clone())
    );
    assert_eq!(find_thread_rollout_path(home.path(), &thread), Some(plain));
}

#[test]
fn a_compressed_indexed_rollout_is_reported_without_falling_back_to_another_file() {
    // Regression: Codex compresses the rollout but keeps the plain path in
    // the index. The lookup then walked all of sessions/ and returned any
    // plain file whose name contained the thread ID.
    let (home, thread, plain) = indexed_home("locate-compressed", 2);
    write_compressed_sibling(&home, &thread);
    write_foreign_rollout_naming(&home, &thread);

    assert!(!plain.exists());
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Compressed
    );
    assert_eq!(find_thread_rollout_path(home.path(), &thread), None);
    // The foreign rollout ends in an active turn; it must not become this
    // thread's state.
    assert_eq!(
        inspect_thread_rollout_state(home.path(), &thread),
        ThreadRolloutState::Unknown
    );
}

#[test]
fn an_index_that_names_the_compressed_file_never_yields_it_as_a_rollout() {
    // Codex records the `.zst` path for archived threads.
    let home = TestRolloutHome::new("locate-indexed-zst");
    let thread = TestRolloutHome::thread_id(3);
    let compressed = home.write(
        "archived_sessions",
        &format!("{}.zst", TestRolloutHome::rollout_name(&thread)),
        b"\x28\xb5\x2f\xfd frame\n",
    );
    home.index_threads(&[(&thread, &compressed)]);

    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Compressed
    );
    assert_eq!(find_thread_rollout_path(home.path(), &thread), None);

    // Once a plain file is beside it again, the plain file wins.
    let plain = home.write(
        "archived_sessions",
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    assert_eq!(
        RolloutFileName::plain_sibling(&compressed),
        Some(plain.clone())
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(plain)
    );
}

#[test]
fn the_plain_file_wins_while_both_forms_exist() {
    let (home, thread, plain) = indexed_home("locate-both", 4);
    write_compressed_sibling(&home, &thread);
    home.write(
        DAY_DIR,
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(plain)
    );
    assert_eq!(
        inspect_thread_rollout_state(home.path(), &thread),
        ThreadRolloutState::ActiveInProgress
    );
}

#[test]
fn a_stale_index_path_falls_back_to_the_newest_plain_file_in_sessions() {
    // Neither the indexed path nor a compressed sibling exists (the file
    // moved), so the walk still finds the thread's rollout.
    let (home, thread, stale) = indexed_home("locate-stale", 5);
    let older = home.write(
        "sessions/2026/02/01",
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    let newer = home.write(
        "sessions/2026/02/02",
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    TestRolloutHome::set_age(&older, Duration::from_secs(7200));
    TestRolloutHome::set_age(&newer, Duration::from_secs(60));
    assert!(!stale.exists());
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(newer.clone())
    );

    // Order on disk does not decide: make the other one newer.
    TestRolloutHome::set_age(&newer, Duration::from_secs(86_400));
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(older)
    );
}

#[test]
fn without_an_index_the_walk_tells_plain_compressed_and_missing_apart() {
    let home = TestRolloutHome::new("locate-walk");
    let (plain_thread, compressed_thread, absent_thread) = (
        TestRolloutHome::thread_id(6),
        TestRolloutHome::thread_id(7),
        TestRolloutHome::thread_id(8),
    );
    let plain = home.write(
        DAY_DIR,
        &TestRolloutHome::rollout_name(&plain_thread),
        ACTIVE_TURN,
    );
    write_compressed_sibling(&home, &compressed_thread);
    // Not a rollout form at all.
    home.write(DAY_DIR, &format!("{absent_thread}.txt"), b"notes");

    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &plain_thread),
        ThreadRolloutLocation::Plain(plain)
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &compressed_thread),
        ThreadRolloutLocation::Compressed
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &absent_thread),
        ThreadRolloutLocation::Missing
    );
    assert_eq!(
        ThreadRolloutLocator::locate(&home.path().join("absent"), &plain_thread),
        ThreadRolloutLocation::Missing
    );
}

#[test]
fn a_thread_the_index_does_not_list_is_found_by_the_walk() {
    let (home, _, _) = indexed_home("locate-unlisted", 9);
    let unlisted = TestRolloutHome::thread_id(10);
    let plain = home.write(
        DAY_DIR,
        &TestRolloutHome::rollout_name(&unlisted),
        ACTIVE_TURN,
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &unlisted),
        ThreadRolloutLocation::Plain(plain)
    );
}

#[test]
fn an_unreadable_index_falls_back_to_the_walk() {
    let home = TestRolloutHome::new("locate-bad-index");
    let thread = TestRolloutHome::thread_id(11);
    home.write("", "state_5.sqlite", b"this is not a database");
    let plain = home.write(
        DAY_DIR,
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(plain)
    );
}

#[test]
fn a_directory_named_like_the_compressed_file_is_not_a_compressed_rollout() {
    let (home, thread, plain) = indexed_home("locate-zst-dir", 12);
    std::fs::create_dir_all(RolloutFileName::compressed_path(&plain)).unwrap();
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Missing
    );
}

#[test]
fn the_walk_prefers_a_plain_rollout_over_a_compressed_one() {
    // A task continued after compression is plain again; an older compressed
    // copy elsewhere must not make it look compressed.
    let home = TestRolloutHome::new("locate-walk-both");
    let thread = TestRolloutHome::thread_id(13);
    let name = TestRolloutHome::rollout_name(&thread);
    let compressed = home.write("sessions/2026/01/01", &format!("{name}.zst"), b"frame");
    let plain = home.write("sessions/2026/02/02", &name, ACTIVE_TURN);
    // Even when the compressed file is the newer of the two.
    TestRolloutHome::set_age(&plain, Duration::from_secs(7200));
    TestRolloutHome::set_age(&compressed, Duration::from_secs(60));

    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(plain)
    );
}

#[test]
fn the_walk_takes_only_the_two_rollout_suffixes() {
    let home = TestRolloutHome::new("locate-walk-suffix");
    let thread = TestRolloutHome::thread_id(14);
    let name = TestRolloutHome::rollout_name(&thread);
    for other in ["zst", "jsonl.gz", "jsonl.zst.tmp", "jsonl.tmp", "json"] {
        let name = name.replace("jsonl", other);
        home.write(DAY_DIR, &name, ACTIVE_TURN);
    }
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Missing
    );
}

#[test]
fn a_lookup_leaves_the_home_as_it_found_it() {
    // sqlite3 creates the database it is asked to open unless told not to.
    let home = TestRolloutHome::new("locate-no-index-created");
    let thread = TestRolloutHome::thread_id(15);
    home.write(
        DAY_DIR,
        &TestRolloutHome::rollout_name(&thread),
        ACTIVE_TURN,
    );
    assert!(matches!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(_)
    ));
    assert_eq!(entry_names(home.path()), ["sessions"]);

    let (indexed, thread, _) = indexed_home("locate-index-untouched", 16);
    write_compressed_sibling(&indexed, &thread);
    let index = indexed.path().join("state_5.sqlite");
    let before = std::fs::read(&index).unwrap();
    assert_eq!(
        ThreadRolloutLocator::locate(indexed.path(), &thread),
        ThreadRolloutLocation::Compressed
    );
    assert_eq!(std::fs::read(&index).unwrap(), before);
    assert_eq!(entry_names(indexed.path()), ["sessions", "state_5.sqlite"]);
}

#[test]
fn the_walk_never_takes_another_threads_rollout() {
    // Regression: without a usable index row the walk matched any name that
    // contained the ID, and a reverted thread's name ends with a second ID.
    let home = TestRolloutHome::new("locate-walk-foreign");
    let thread = TestRolloutHome::thread_id(17);
    let foreign = write_foreign_rollout_naming(&home, &thread);
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Missing
    );
    assert_eq!(
        inspect_thread_rollout_state(home.path(), &thread),
        ThreadRolloutState::Unknown
    );
    // The same name compressed does not make this thread look compressed.
    std::fs::rename(&foreign, RolloutFileName::compressed_path(&foreign)).unwrap();
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Missing
    );
    // An empty or partial ID owns nothing.
    for id in ["", &thread[..35], &thread[1..]] {
        assert_eq!(
            ThreadRolloutLocator::locate(home.path(), id),
            ThreadRolloutLocation::Missing,
            "{id:?}"
        );
    }
}

#[test]
fn the_walk_finds_a_reverted_threads_own_rollout() {
    let home = TestRolloutHome::new("locate-walk-reverted");
    let thread = TestRolloutHome::thread_id(18);
    let rollout_id = TestRolloutHome::thread_id(0xbeef);
    let own = home.write(
        DAY_DIR,
        &format!("rollout-2026-01-02T03-04-05-{thread}_{rollout_id}.jsonl"),
        ACTIVE_TURN,
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Plain(own)
    );
    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &rollout_id),
        ThreadRolloutLocation::Missing
    );
}

#[test]
fn the_walk_follows_no_symlink() {
    let home = TestRolloutHome::new("locate-walk-symlink");
    let thread = TestRolloutHome::thread_id(19);
    let name = TestRolloutHome::rollout_name(&thread);
    let outside = home.write("elsewhere/day", &name, ACTIVE_TURN);
    let sessions = home.path().join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    std::os::unix::fs::symlink(outside.parent().unwrap(), sessions.join("linked-day")).unwrap();
    std::os::unix::fs::symlink(&outside, sessions.join(&name)).unwrap();
    // A link back to the root would otherwise be walked until the path
    // grows too long.
    std::os::unix::fs::symlink(&sessions, sessions.join("loop")).unwrap();

    assert_eq!(
        ThreadRolloutLocator::locate(home.path(), &thread),
        ThreadRolloutLocation::Missing
    );
}
