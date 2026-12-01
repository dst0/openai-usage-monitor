use super::runner_label_violations;
use crate::fixtures::{compliant, with, SHA};

const BUILD_RUNNER: &str = "    runs-on: macos-15\n";

fn assert_rejected(text: &str, reason: &str) {
    let v = runner_label_violations(text);
    assert_eq!(v.len(), 1, "{text}\n{v:?}");
    assert!(v[0].contains(reason), "{reason}: {v:?}");
}

#[test]
fn allowed_labels_comply() {
    assert_eq!(runner_label_violations(&compliant()), Vec::<String>::new());
    for spelling in ["\"macos-15\"", "'macos-15'", "macos-15 # arm64"] {
        let text = with(BUILD_RUNNER, &format!("    runs-on: {spelling}\n"));
        assert_eq!(runner_label_violations(&text), Vec::<String>::new(), "{spelling}");
    }
}

/// Regression (run 43236142676): GitHub cancelled every required job on the
/// retired `macos-14` image one second after it started, with no steps.
#[test]
fn retired_image_is_rejected() {
    assert_rejected(&with(BUILD_RUNNER, "    runs-on: macos-14\n"), "`macos-14`");
}

#[test]
fn floating_unlisted_and_unreadable_labels_are_rejected() {
    for label in [
        "macos-latest",
        "macos-15-large",
        "macos-13",
        "ubuntu-latest",
        "self-hosted",
        "${{ matrix.os }}",
        "[macos-15]",
        "",
    ] {
        assert_rejected(
            &with(BUILD_RUNNER, &format!("    runs-on: {label}\n")),
            "not one of",
        );
    }
    // A block list hides the label from the line reader: its value is empty.
    let block = with(BUILD_RUNNER, "    runs-on:\n      - macos-15\n");
    assert_rejected(&block, "not one of");
}

#[test]
fn missing_runs_on_is_rejected() {
    assert_rejected(&with(BUILD_RUNNER, ""), "no `runs-on:`");
}

/// A step property named `runs-on` is not the job's runner.
#[test]
fn step_level_runs_on_does_not_count() {
    let text = with(
        BUILD_RUNNER,
        "    timeout-minutes: 1\n    steps:\n      - runs-on: macos-15\n        run: echo\n",
    );
    assert!(
        runner_label_violations(&text)
            .iter()
            .any(|v| v.contains("job `build` has no `runs-on:`")),
        "{text}"
    );
}

#[test]
fn reusable_workflow_jobs_need_no_runner() {
    let reusable = with(
        "    runs-on: macos-15\n    timeout-minutes: 5\n    steps:\n      - name: Clippy\n        run: cargo clippy --locked\n",
        &format!("    uses: org/repo/.github/workflows/lint.yml@{SHA} # v1.0.0\n"),
    );
    // `with` replaces the first match, the build job's runner block; the
    // lint job keeps its own allowed runner.
    assert_eq!(runner_label_violations(&reusable), Vec::<String>::new());
}

#[test]
fn every_job_is_checked() {
    let text = compliant().replace("runs-on: macos-15", "runs-on: macos-14");
    let v = runner_label_violations(&text);
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v[0].contains("`build`") && v[1].contains("`lint`"), "{v:?}");
}
