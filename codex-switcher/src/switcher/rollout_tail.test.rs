use super::RolloutTail;
use std::path::{Path, PathBuf};

fn rollout(label: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "codex-rollout-tail-{label}-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::write(&path, bytes).unwrap();
    path
}

fn lines_of(label: &str, bytes: &[u8], max_bytes: u64) -> Vec<String> {
    let path = rollout(label, bytes);
    let lines = RolloutTail::read(&path, max_bytes)
        .lines()
        .into_iter()
        .map(str::to_owned)
        .collect();
    std::fs::remove_file(path).unwrap();
    lines
}

#[test]
fn a_missing_rollout_is_an_empty_tail() {
    let missing = Path::new("/nonexistent/codex-rollout-tail/rollout.jsonl");
    assert!(RolloutTail::read(missing, 1024).lines().is_empty());
}

#[test]
fn an_unterminated_final_record_empties_the_tail() {
    assert!(lines_of("unterminated", b"{\"a\":1}\n{\"b\":2}", 1024).is_empty());
}

#[test]
fn invalid_utf8_in_a_kept_record_empties_the_tail() {
    assert!(lines_of("invalid-utf8", b"{\"a\":\"\xff\"}\n", 1024).is_empty());
}

#[test]
fn a_seek_inside_the_only_record_keeps_nothing() {
    let record = format!("{}\n", "x".repeat(100));
    assert!(lines_of("one-record", record.as_bytes(), 50).is_empty());
}

#[test]
fn a_seek_that_splits_a_record_drops_only_that_fragment() {
    let content = b"{\"first\":1}\n{\"second\":2}\n";
    let max_bytes = "{\"second\":2}\n".len() as u64 + 3;
    assert_eq!(lines_of("split", content, max_bytes), ["{\"second\":2}"]);
}

#[test]
fn a_tail_longer_than_the_file_keeps_every_record_trimmed() {
    assert_eq!(
        lines_of("whole", b"  {\"a\":1}  \r\n\n\t\n{\"b\":2}\n", 1 << 20),
        ["{\"a\":1}", "{\"b\":2}"]
    );
}
