use super::RolloutFileName;
use std::path::{Path, PathBuf};

const THREAD: &str = "019d4e9f-6555-79f1-84b6-758870d2c70a";
const ROLLOUT: &str = "01a081c6-c36c-77d2-b86a-d97119abbffb";

#[test]
fn an_ordinary_rollout_name_is_plain_and_its_zst_form_is_compressed() {
    let name = format!("rollout-2026-04-03T00-36-02-{THREAD}.jsonl");
    assert!(RolloutFileName::is_plain(&name));
    assert!(!RolloutFileName::is_compressed(&name));
    let compressed = format!("{name}.zst");
    assert!(RolloutFileName::is_compressed(&compressed));
    assert!(!RolloutFileName::is_plain(&compressed));
}

#[test]
fn a_reverted_thread_name_with_a_second_id_is_canonical() {
    let name = format!("rollout-2026-09-09T02-08-02-{THREAD}_{ROLLOUT}.jsonl");
    assert!(RolloutFileName::is_plain(&name));
    assert!(RolloutFileName::is_compressed(&format!("{name}.zst")));
}

#[test]
fn names_that_are_not_canonical_rollouts_are_neither_form() {
    for name in [
        format!(".rollout-2026-04-03T00-36-02-{THREAD}.jsonl.cxi-0123456789abcdef.tmp"),
        format!("rollout-compress-2026-04-03T00-36-02-{THREAD}.jsonl"),
        format!("rollout-2026-04-03 00-36-02-{THREAD}.jsonl"),
        format!("rollout-2026-04-03T00-36-02_{THREAD}.jsonl"),
        format!("rollout-2026-04-03T00-36-0é-{THREAD}.jsonl"),
        "rollout-2026-04-03T00-36-02-not-a-thread-id.jsonl".to_string(),
        format!("rollout-2026-04-03T00-36-02-{THREAD}_garbage.jsonl"),
        format!("rollout-2026-04-03T00-36-02-{THREAD}_.jsonl"),
        format!("session-2026-04-03T00-36-02-{THREAD}.jsonl"),
        format!("rollout-2026-04-03T00-36-02-{THREAD}.json"),
        format!("rollout-2026-04-03T00-36-02-{THREAD}.jsonl.gz"),
        "rollout-2026-04-03T00-36-02-.jsonl".to_string(),
        "rollout-2026-04-03T00-36-02.jsonl".to_string(),
        "rollout-.jsonl".to_string(),
        ".zst".to_string(),
        String::new(),
    ] {
        assert!(!RolloutFileName::is_plain(&name), "plain: {name}");
        assert!(
            !RolloutFileName::is_compressed(&format!("{name}.zst")),
            "compressed: {name}.zst"
        );
    }
}

#[test]
fn a_doubly_compressed_name_is_not_a_rollout() {
    let name = format!("rollout-2026-04-03T00-36-02-{THREAD}.jsonl.zst.zst");
    assert!(!RolloutFileName::is_plain(&name));
    assert!(!RolloutFileName::is_compressed(&name));
}

#[test]
fn compressed_and_plain_paths_round_trip() {
    let plain = PathBuf::from(format!(
        "/home/sessions/2026/04/03/rollout-2026-04-03T00-36-02-{THREAD}.jsonl"
    ));
    let compressed = RolloutFileName::compressed_path(&plain);
    assert_eq!(
        compressed.file_name().and_then(|name| name.to_str()),
        Some(format!("rollout-2026-04-03T00-36-02-{THREAD}.jsonl.zst").as_str())
    );
    assert_eq!(compressed.parent(), plain.parent());
    assert_eq!(RolloutFileName::plain_sibling(&compressed), Some(plain));
}

#[test]
fn plain_sibling_needs_the_whole_jsonl_zst_suffix() {
    assert_eq!(
        RolloutFileName::plain_sibling(Path::new("/home/any-name.jsonl.zst")),
        Some(PathBuf::from("/home/any-name.jsonl"))
    );
    for path in [
        "/home/rollout.jsonl",
        "/home/archive.tar.zst",
        "/home/rollout.jsonl.zst.tmp",
        "/home/.zst",
        "",
    ] {
        assert_eq!(
            RolloutFileName::plain_sibling(Path::new(path)),
            None,
            "{path}"
        );
    }
}
