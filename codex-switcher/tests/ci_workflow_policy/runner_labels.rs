//! Every job runs on a GitHub-hosted image the repository has checked. When
//! GitHub retires an image, jobs that still name it are cancelled within a
//! second, before any step runs; on 2026-11-12 that happened to all three
//! required checks on `macos-14` and went unnoticed behind a direct push. A
//! label outside `ALLOWED_RUNNER_LABELS`, a floating `-latest` label, an
//! expression, a list, or a missing `runs-on:` fails this rule, so moving to
//! another image is a reviewed change to the allowlist, the workflow, and the
//! docs together.

use crate::workflow_jobs::jobs;

/// Runner labels the workflows may use: the macOS 15 arm64 image, which has
/// the Swift toolchain `scripts/test_swift.sh` needs and `/usr/bin/lockf`.
pub const ALLOWED_RUNNER_LABELS: [&str; 1] = ["macos-15"];

pub fn runner_label_violations(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for job in jobs(text) {
        let runners = job.props.iter().filter(|(k, _, _)| k == "runs-on").count();
        if runners > 1 {
            out.push(format!("job `{}` repeats `runs-on:`", job.id));
            continue;
        }
        // A job that calls a reusable workflow runs that workflow's jobs and
        // may not name a runner of its own.
        if job.prop("uses").is_some() {
            if runners > 0 {
                out.push(format!("job `{}` sets both `uses:` and `runs-on:`", job.id));
            }
            continue;
        }
        match job.prop("runs-on") {
            None => out.push(format!("job `{}` has no `runs-on:`", job.id)),
            Some(label) if ALLOWED_RUNNER_LABELS.contains(&label) => {}
            Some("") => out.push(format!(
                "job `{}` has a block `runs-on:`, not one of {ALLOWED_RUNNER_LABELS:?}",
                job.id
            )),
            Some(label) => out.push(format!(
                "job `{}` runs on `{label}`, not one of {ALLOWED_RUNNER_LABELS:?}; \
                 retired or floating images cancel or move required checks",
                job.id
            )),
        }
    }
    out
}

#[cfg(test)]
#[path = "runner_labels.test.rs"]
mod tests;
