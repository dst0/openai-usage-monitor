use std::fs::{File, FileTimes};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

static NEXT_HOME: AtomicU64 = AtomicU64::new(0);

/// A private Codex home for rollout storage tests. Code under test receives
/// the path explicitly, so these tests never set or read `CODEX_HOME`.
pub(crate) struct TestRolloutHome {
    path: PathBuf,
}

impl TestRolloutHome {
    pub(crate) fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "codex-rollout-storage-{label}-{}-{}",
            std::process::id(),
            NEXT_HOME.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).expect("test home must be new");
        let path = std::fs::canonicalize(path).expect("test home must canonicalize");
        Self { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// A deterministic thread ID for test number `n`.
    pub(crate) fn thread_id(n: u32) -> String {
        format!("019d4e9f-6555-79f1-84b6-{n:012x}")
    }

    /// The canonical plain rollout basename of `thread_id`.
    pub(crate) fn rollout_name(thread_id: &str) -> String {
        format!("rollout-2026-01-02T03-04-05-{thread_id}.jsonl")
    }

    /// Writes `bytes` to `<home>/<directory>/<name>` and returns the path.
    pub(crate) fn write(&self, directory: &str, name: &str, bytes: &[u8]) -> PathBuf {
        write_under(&self.path, directory, name, bytes)
    }

    /// Records `rows` (thread ID, rollout path) in a new thread index.
    pub(crate) fn index_threads(&self, rows: &[(&str, &Path)]) {
        index_threads_at(&self.path, rows);
    }

    /// Dates `path` `age` in the past.
    pub(crate) fn set_age(path: &Path, age: Duration) {
        File::options()
            .write(true)
            .open(path)
            .expect("fixture file must open")
            .set_times(FileTimes::new().set_modified(SystemTime::now() - age))
            .expect("fixture time must be set");
    }
}

impl Drop for TestRolloutHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Records `rows` (thread ID, rollout path) as unarchived user threads in a
/// new thread index under `home`.
pub(crate) fn index_threads_at(home: &Path, rows: &[(&str, &Path)]) {
    let mut sql = String::from(
        "CREATE TABLE threads (id TEXT PRIMARY KEY, archived INTEGER, thread_source TEXT, updated_at INTEGER, rollout_path TEXT);",
    );
    for (id, rollout) in rows {
        sql.push_str(&format!(
            "INSERT INTO threads VALUES ('{id}', 0, 'user', 0, '{}');",
            rollout.display()
        ));
    }
    let status = Command::new("/usr/bin/sqlite3")
        .args(["-init", "/dev/null"])
        .arg(home.join("state_5.sqlite"))
        .arg(sql)
        .status()
        .expect("sqlite3 must start");
    assert!(status.success(), "thread index fixture was not created");
}

/// How many rows the thread index under `home` holds.
pub(crate) fn indexed_thread_count(home: &Path) -> String {
    let output = Command::new("/usr/bin/sqlite3")
        .args(["-init", "/dev/null", "-readonly"])
        .arg(home.join("state_5.sqlite"))
        .arg("SELECT count(*) FROM threads;")
        .output()
        .expect("sqlite3 must start");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// The sorted names of the entries directly in `directory`.
pub(crate) fn entry_names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .expect("directory must be listed")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Writes `bytes` to `<home>/<directory>/<name>` and returns the path.
pub(crate) fn write_under(home: &Path, directory: &str, name: &str, bytes: &[u8]) -> PathBuf {
    let directory = home.join(directory);
    std::fs::create_dir_all(&directory).expect("fixture directory must be created");
    let path = directory.join(name);
    std::fs::write(&path, bytes).expect("fixture file must be written");
    path
}

/// The bytes of a compressed rollout as the report sees them: a zstd frame
/// header that records `original_len`, then `payload_len` filler bytes. The
/// payload is not a decodable frame; nothing in the Monitor decodes one.
pub(crate) fn compressed_fixture(original_len: u32, payload_len: usize) -> Vec<u8> {
    let mut bytes = vec![0x28, 0xB5, 0x2F, 0xFD, 0xA0];
    bytes.extend_from_slice(&original_len.to_le_bytes());
    bytes.resize(bytes.len() + payload_len, 0xEE);
    bytes
}
