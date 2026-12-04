# 2026-12-02 — Storage errors discarded the errno that explained them

- **Status:** Resolved
- **Task/context:** Diagnosing repeated storage failures in `~/.codex/account-switcher-daemon.err` while the disk was 97% full.
- **Unexpected observation or failure:** "Temporary accounts registry could not be created" appeared 16 times (including 2026-12-01) and "Active credential file could not be opened safely" 694 times in bursts. Neither said whether the cause was ENOENT, ELOOP, ENOSPC, EACCES, or EMFILE, so a full disk, a missing signed-out `auth.json`, a symlink attack, and descriptor exhaustion looked identical.
- **Evidence:** The call sites used `.map_err(|_| "…".to_string())`, deliberately dropping the `io::Error` to avoid leaking paths.
- **Approaches tried:**
  - **Attempt:** Append `io::Error`'s `Display`.
    - **Outcome:** Rejected
    - **Why:** OS errors carry no path, but a custom `io::Error` can carry arbitrary text.
  - **Attempt:** Append only the errno name, or the `io::ErrorKind` name for a non-OS error.
    - **Outcome:** Worked
    - **Why:** It names the cause and cannot carry a path or file content.
- **Root cause:** Path-safety was achieved by discarding the whole error instead of selecting its safe part.
- **Resolution:** `storage::io_failure_cause::IoFailureCause::describe` appends `(<ERRNO>)` across `storage*`, the direct-switch and distribution journals, and the manual-reset store. A missing `auth.json` now reads "Active credential file is missing". `EEXIST` on the first-switch hard link keeps "appeared before first switch commit".
- **Verification:** Regression tests for the registry staging failure (EACCES via a read-only home), registry and auth symlinks (ELOOP), and missing auth (both reader and compare-write) failed before the change and pass after it.
- **Prevention/follow-up:** `IoFailureCause` documents the rule at its definition; the regression tests pin the message format. Other `map_err(|_| …)` file errors outside storage and the journals still drop their cause.
- **Reusable learning:** To keep a path out of an error, keep the errno name and drop the rest; never drop the whole `io::Error`.
- **References:** `codex-switcher/src/storage/io_failure_cause.rs`, `codex-switcher/src/storage/io_failure_cause.test.rs`.
