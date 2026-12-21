use super::DaemonLogRotationService;
use std::cell::Cell;
use std::io;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::ExitStatus;

fn logs(label: &str, sizes: &[usize]) -> (PathBuf, Vec<PathBuf>) {
    let root = std::env::temp_dir().join(format!(
        "codex-daemon-log-rotation-{label}-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&root).unwrap();
    let paths = sizes
        .iter()
        .enumerate()
        .map(|(index, size)| {
            let path = root.join(format!("log-{index}.log"));
            std::fs::write(&path, vec![b'x'; *size]).unwrap();
            path
        })
        .collect();
    (root, paths)
}

#[test]
fn logs_below_the_size_start_no_child() {
    let (root, paths) = logs("below", &[0, 99, 50]);
    let started = Cell::new(false);
    let outcome = DaemonLogRotationService::run_if_needed_with(&paths, 100, || {
        started.set(true);
        Ok(ExitStatus::from_raw(0))
    });
    assert_eq!(outcome, None);
    assert!(!started.get());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_logs_start_no_child() {
    let paths = [PathBuf::from("/nonexistent/codex-monitor/switcher.log")];
    let outcome = DaemonLogRotationService::run_if_needed_with(&paths, 1, || {
        panic!("no child for a missing log")
    });
    assert_eq!(outcome, None);
}

#[test]
fn a_log_at_its_size_starts_one_child() {
    let (root, paths) = logs("due", &[10, 100, 0]);
    let started = Cell::new(0);
    let outcome = DaemonLogRotationService::run_if_needed_with(&paths, 100, || {
        started.set(started.get() + 1);
        Ok(ExitStatus::from_raw(0))
    });
    assert_eq!(outcome, Some(Ok(())));
    assert_eq!(started.get(), 1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_failed_child_is_reported() {
    let (root, paths) = logs("failed", &[200]);
    assert_eq!(
        DaemonLogRotationService::run_if_needed_with(&paths, 100, || Ok(ExitStatus::from_raw(
            1 << 8
        ))),
        Some(Err("exit status: 1".into()))
    );
    let not_started = DaemonLogRotationService::run_if_needed_with(&paths, 100, || {
        Err(io::Error::from_raw_os_error(libc::ENOENT))
    })
    .unwrap()
    .unwrap_err();
    assert!(
        not_started.starts_with("Log rotation child could not start"),
        "{not_started}"
    );
    std::fs::remove_dir_all(root).unwrap();
}
