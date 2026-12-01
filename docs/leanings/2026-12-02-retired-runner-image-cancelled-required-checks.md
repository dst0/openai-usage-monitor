# 2026-12-02 — A retired runner image cancelled every required check, and a direct push hid it

- **Status:** Resolved
- **Task/context:** Reviewing CI history while analyzing the Monitor's logs from 2026-11-12 to 2026-12-02. `.github/workflows/ci.yml` ran its three required jobs (`🦀 Rust Core Tests (cxi / codex-mon)`, `🍏 Swift Menu Bar App Tests`, `🔒 Security & Privacy Scan`) on `runs-on: macos-14`.
- **Unexpected observation or failure:** Run 43236142676 for `a5ff6a4` on `main` (push, 2026-11-12) ended `cancelled`. All three required jobs were cancelled one second after they started, with zero steps and no logs. The non-required `🔐 Installer Lock with lockf (macOS 15)` job in the same run passed. Nobody noticed for three weeks.
- **Evidence:** The job annotation read "The configuration 'macos-14-arm64-us-default' is not supported". The last successful `main` run was 39683713559 on 2026-10-21, still on `macos-14`. `a5ff6a4` reached `main` by a direct push, not a pull request: branch protection has `enforce_admins: false`, so the owner's push skipped the required checks, and a cancelled push run raises no failure notification.
- **Approaches tried:**
  - **Attempt:** Read the job logs for a failing step.
    - **Outcome:** Did not work
    - **Why:** No step ran. The only evidence is the run annotation, which `gh run view --log` does not show; read it from the run summary or the checks API.
  - **Attempt:** Move the required jobs to `macos-15` (arm64), keeping their names, and add a policy rule that allows only reviewed runner labels.
    - **Outcome:** Worked
    - **Why:** `macos-15` is a supported GitHub-hosted image, already used by the installer-lock job, with a Swift toolchain that builds the menu bar app and `/usr/bin/lockf`.
- **Root cause:** GitHub retired the `macos-14` hosted image. A job that names a retired image is cancelled before it runs, and a cancelled required check is neither green nor a loud failure. The only commit since then went straight to `main`, so no pull request ever waited on the missing checks.
- **Resolution:** All jobs in `ci.yml` run on `macos-15`. `codex-switcher/tests/ci_workflow_policy/runner_labels.rs` rejects any `runs-on:` outside `ALLOWED_RUNNER_LABELS` (now only `macos-15`), a floating `-latest` label, an expression, a list, or a missing runner. The installer-lock job's comment now says why it still exists: it fails if `lockf` disappears, where `tests/install_lock.sh` would only skip its lockf cases.
- **Verification:** `cargo test --locked --test ci_workflow_policy` passes, including the retired-label regression `retired_image_is_rejected`. All required checks passed on the fix PR's head SHA on `macos-15`, which also validated the code of `a5ff6a4`.
- **Prevention/follow-up:** Changing runner images is now a reviewed edit to the allowlist, the workflow, and this documentation together. Recommend enabling `enforce_admins` on `main` so an owner's push cannot skip the required checks; that is a repository-settings change for the owner. When GitHub announces an image retirement, move before the cutoff.
- **Reusable learning:** A cancelled run with zero steps is an infrastructure signal, not a flake: read its annotations. Pin runner labels to a reviewed allowlist, and do not push to a protected branch around its required checks, because nothing else will notice when those checks stop running.
- **References:** `.github/workflows/ci.yml`, `codex-switcher/tests/ci_workflow_policy/runner_labels.rs`, `codex-switcher/tests/ci_workflow_policy/runner_labels.test.rs`, `scripts/setup-github-protection.sh`, GitHub Actions runs 43236142676 and 39683713559.
