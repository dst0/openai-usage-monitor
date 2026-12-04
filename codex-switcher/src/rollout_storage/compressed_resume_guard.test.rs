use super::CompressedResumeGuard;
use crate::rollout_storage::test_rollout_home::{indexed_thread_count, TestRolloutHome};

const DAY_DIR: &str = "sessions/2026/01/02";

fn home_with_indexed_thread(label: &str, n: u32) -> (TestRolloutHome, String) {
    let home = TestRolloutHome::new(label);
    let thread = TestRolloutHome::thread_id(n);
    let plain = home
        .path()
        .join(DAY_DIR)
        .join(TestRolloutHome::rollout_name(&thread));
    home.index_threads(&[(&thread, &plain)]);
    (home, thread)
}

#[test]
fn a_compressed_thread_is_refused_with_the_way_to_continue_it() {
    let (home, thread) = home_with_indexed_thread("guard-compressed", 1);
    let name = format!("{}.zst", TestRolloutHome::rollout_name(&thread));
    home.write(DAY_DIR, &name, b"\x28\xb5\x2f\xfd frame");

    let refusal = CompressedResumeGuard::refusal(home.path(), &thread).expect("must refuse");

    assert!(refusal.contains("stored compressed"), "{refusal}");
    assert!(refusal.contains("has sent nothing"), "{refusal}");
    assert!(
        refusal.ends_with(&format!("codex://threads/{thread}")),
        "{refusal}"
    );
}

#[test]
fn plain_and_unknown_threads_go_on_to_ordinary_resume() {
    let (home, thread) = home_with_indexed_thread("guard-plain", 2);
    assert_eq!(CompressedResumeGuard::refusal(home.path(), &thread), None);
    home.write(DAY_DIR, &TestRolloutHome::rollout_name(&thread), b"{}\n");
    assert_eq!(CompressedResumeGuard::refusal(home.path(), &thread), None);
    assert_eq!(
        CompressedResumeGuard::refusal(home.path(), &TestRolloutHome::thread_id(3)),
        None
    );
}

#[test]
fn a_malformed_id_never_reaches_the_index_query_or_the_walk() {
    let (home, thread) = home_with_indexed_thread("guard-malformed", 4);
    let name = format!("{}.zst", TestRolloutHome::rollout_name(&thread));
    home.write(DAY_DIR, &name, b"\x28\xb5\x2f\xfd frame");
    // Each of these would match the compressed file by substring or SQL.
    let malformed = [
        String::new(),
        "019d4e9f".to_string(),
        thread[..35].to_string(),
        "' OR '1'='1".to_string(),
        format!("{thread}'; DROP TABLE threads; --"),
        format!("codex://threads/{thread}"),
    ];
    for id in &malformed {
        assert_eq!(
            CompressedResumeGuard::refusal(home.path(), id),
            None,
            "{id}"
        );
    }
    // No ID above was run as SQL: the row is still there.
    assert_eq!(indexed_thread_count(home.path()), "1");
    assert!(CompressedResumeGuard::refusal(home.path(), &thread).is_some());
}
