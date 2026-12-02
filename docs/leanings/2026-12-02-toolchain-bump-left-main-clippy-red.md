# 2026-12-02 — The 1.99.1 toolchain bump left a Clippy failure on main

- **Status:** Resolved
- **Task/context:** Running the required Clippy gate on a branch cut from `main` after the Rust 1.99.1 pin and the recovery-target prune commit landed.
- **Unexpected observation or failure:** `cargo clippy --workspace --all-targets --locked -- -D warnings` failed with `needless_borrow` twice in `src/recovery/deferred_manifest_filter.test.rs`, a file this branch did not touch.
- **Evidence:** `origin/main` contains `prune_and_load_active(&home.path())` at both lines.
- **Approaches tried:**
  - **Attempt:** Drop the extra borrow.
    - **Outcome:** Worked
    - **Why:** `home.path()` already returns a reference.
- **Root cause:** The test landed without the gate passing on the combined tree under the pinned toolchain.
- **Resolution:** Removed the borrow in this branch.
- **Verification:** Clippy is clean on the branch.
- **Prevention/follow-up:** Run Clippy on the combined tree after any merge into `main`, as AGENTS.md already requires after rebasing.
- **Reusable learning:** A green branch is not a green main; check `main` itself when an untouched file fails a gate.
- **References:** `codex-switcher/src/recovery/deferred_manifest_filter.test.rs`.
