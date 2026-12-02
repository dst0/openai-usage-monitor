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
        assert_eq!(
            runner_label_violations(&text),
            Vec::<String>::new(),
            "{spelling}"
        );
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

/// A step property named `runs-on` is not the job's runner, whether the
/// step list is indented under `steps:` or written flush with it.
#[test]
fn step_level_runs_on_does_not_count() {
    for steps in ["      - runs-on: macos-15\n", "    - runs-on: macos-15\n"] {
        let text = compliant().replacen(
            "    runs-on: macos-15\n    timeout-minutes: 30\n    steps:\n",
            &format!("    timeout-minutes: 30\n    steps:\n{steps}"),
            1,
        );
        assert_ne!(text, compliant(), "fixture lacks the build header");
        assert_eq!(
            runner_label_violations(&text),
            vec!["job `build` has no `runs-on:`".to_string()],
            "{text}"
        );
    }
}

#[test]
fn repeated_runs_on_is_rejected() {
    // The reader keeps the first value, so an allowed first label would
    // otherwise hide a retired second one.
    let text = with(
        BUILD_RUNNER,
        "    runs-on: macos-15\n    runs-on: macos-14\n",
    );
    assert_rejected(&text, "repeats `runs-on:`");
}

#[test]
fn mappings_and_flow_bodies_are_rejected() {
    for value in ["{group: g, labels: macos-15}", "{ labels: [macos-15] }"] {
        assert_rejected(
            &with(BUILD_RUNNER, &format!("    runs-on: {value}\n")),
            "not one of",
        );
    }
    let block = with(BUILD_RUNNER, "    runs-on:\n      group: g\n");
    assert_rejected(&block, "block `runs-on:`");
    // The reader unquotes keys, so a quoted key cannot hide the label.
    assert_rejected(
        &with(BUILD_RUNNER, "    \"runs-on\": macos-14\n"),
        "`macos-14`",
    );
}

const REUSABLE_LINT: &str = "    runs-on: macos-15\n    timeout-minutes: 5\n    steps:\n      - name: Clippy\n        run: cargo clippy --locked\n";

fn reusable_lint() -> String {
    with(
        REUSABLE_LINT,
        &format!("    uses: org/repo/.github/workflows/lint.yml@{SHA} # v1.0.0\n"),
    )
}

#[test]
fn reusable_workflow_jobs_need_no_runner() {
    assert_eq!(
        runner_label_violations(&reusable_lint()),
        Vec::<String>::new()
    );
    // A skipped reusable job must not end the scan: a later job still counts.
    let later = format!(
        "{}  late:\n    runs-on: macos-14\n    timeout-minutes: 5\n    steps:\n      - run: echo\n",
        reusable_lint()
    );
    assert_eq!(
        runner_label_violations(&later),
        vec!["job `late` runs on `macos-14`, not one of [\"macos-15\"]; \
             retired or floating images cancel or move required checks"
            .to_string()]
    );
}

#[test]
fn reusable_workflow_job_may_not_name_a_runner() {
    let text = reusable_lint().replace("    uses: org/", "    runs-on: macos-14\n    uses: org/");
    assert_rejected(&text, "both `uses:` and `runs-on:`");
}

#[test]
fn every_job_is_checked() {
    let text = compliant().replace("runs-on: macos-15", "runs-on: macos-14");
    let v = runner_label_violations(&text);
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v[0].contains("`build`") && v[1].contains("`lint`"), "{v:?}");
}
