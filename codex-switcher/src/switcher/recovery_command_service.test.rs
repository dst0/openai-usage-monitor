use super::resume_thread_interactive;
use crate::rollout_storage::test_rollout_home::{
    compressed_fixture, entry_names, index_threads_at, write_under, TestRolloutHome,
};
use crate::storage::test_codex_home::TestCodexHome;

const DAY_DIR: &str = "sessions/2026/01/02";

#[test]
fn resume_of_a_compressed_thread_is_refused_before_desktop_is_probed() {
    // Past the refusal, resume reads the live process table, which a test
    // build forbids: reaching it would panic instead of returning this error.
    let home = TestCodexHome::new("resume-compressed");
    let thread = TestRolloutHome::thread_id(1);
    let name = TestRolloutHome::rollout_name(&thread);
    index_threads_at(
        home.path(),
        &[(&thread, &home.path().join(DAY_DIR).join(&name))],
    );
    write_under(
        home.path(),
        DAY_DIR,
        &format!("{name}.zst"),
        &compressed_fixture(900, 21),
    );

    // Every spelling `cxi resume` accepts, including the link the refusal
    // itself prints.
    for spelling in [
        thread.clone(),
        format!("codex://threads/{thread}"),
        format!("  chatgpt://threads/{thread}/ "),
    ] {
        let refusal = resume_thread_interactive(Some(&spelling)).expect_err("must refuse");
        assert!(refusal.contains("stored compressed"), "{refusal}");
        assert!(
            refusal.ends_with(&format!("codex://threads/{thread}")),
            "{refusal}"
        );
    }

    // Nothing was planned or journalled: only the operation lock is new.
    assert_eq!(
        entry_names(home.path()),
        ["desktop-recovery.lock", "sessions", "state_5.sqlite"]
    );
}
