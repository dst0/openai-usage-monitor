# 2026-12-13 — Recovery lines put the reason after the task ID

- **Status:** Resolved
- **Task/context:** Runtime log review for `docs/specs/2026-12-13-runtime-log-review-and-improvement-plan.md`.
- **Unexpected observation or failure:** Fourteen `RECOVERY_FAILED` lines in the daemon's stderr (one run verified 0 of 13 tasks) read only `RECOVERY_FAILED thread=<ref>`; the reason the call site writes was gone, so none of the failures could be explained.
- **Evidence:** The call sites wrote `RECOVERY_FAILED thread={id} reason={error}` (also `RECOVERY_SKIPPED`, `DEFERRED_RECOVERY_UNVERIFIED`, `RECOVERY_DEFERRED_TARGET_CLAIMED`). The redactor ends an unquoted `thread=` value at whitespace only when it is a UUID; otherwise it hides the value and the rest of the line. Whether the live writer or the install-time historical pass hid these tails could not be established from the files; either way nothing after an unbounded value survives. AGENTS.md already required the sensitive field after the reasons.
- **Approaches tried:**
  - **Attempt:** Rely on the UUID boundary for task IDs.
    - **Outcome:** Did not work
    - **Why:** Preparation failures are where malformed or legacy IDs appear, so the reason is lost exactly when it matters.
  - **Attempt:** Build the lines in `RecoveryLogLine` with the reason first and `thread=` last.
    - **Outcome:** Worked
    - **Why:** Whatever the ID looks like, the redactor can only hide what follows it.
- **Root cause:** The call sites predate the ordering rule and were not updated when it was written.
- **Resolution:** All four lines go through `RecoveryLogLine`.
- **Verification:** `codex-switcher/src/recovery/recovery_log_line.test.rs` passes each line through `sanitize_text` for a UUID and a malformed ID, and shows the old order loses the reason.
- **Prevention/follow-up:** None beyond the existing AGENTS.md rule.
- **Reusable learning:** Put every reason, count, and error text before the single sensitive field of a log line, and prove it with the real line through `sanitize_text` and a non-UUID identifier.
- **References:** `codex-switcher/src/recovery/recovery_log_line.rs`.
