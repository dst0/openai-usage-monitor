# 2026-12-02 — A per-tick audit line shortened log retention to under three days

- **Status:** Resolved
- **Task/context:** Same log review as [the weekly-only watchdog learning](2026-12-02-weekly-only-watchdog-ran-full-ticks-every-3s.md).
- **Unexpected observation or failure:** `[AUDIT] Active account_ref=...` was written on every daemon tick: 25,355 of the 52,045 retained lines. During watchdog storms the 512 KB `switcher.log` rotated about every three hours, so the 20-archive retention covered less than three days and older evidence was gone.
- **Evidence:** Line counts over all retained archives and the live log; archive file timestamps show rotations hours apart during storms.
- **Approaches tried:**
  - **Attempt:** Drop the line.
    - **Outcome:** Rejected.
    - **Why:** It records which account the daemon treated as active, which matters when diagnosing a switch.
  - **Attempt:** Write it when its content (account, sprint, weekly, credits) changes, plus an hourly heartbeat, in the daemon loop; one-shot ticks still write it every time.
    - **Outcome:** Worked.
    - **Why:** Changes stay visible at once; an unchanged state costs 24 lines a day.
- **Root cause:** A per-tick diagnostic multiplied by an unthrottled tick rate.
- **Resolution:** `DaemonAuditLog` (`codex-switcher/src/distribution/daemon_audit_log.rs`) used by `log_active_audit` in `daemon_tick_service.rs`. The change key compares unsanitized values in memory, because the redacted `account_ref` is not a stable comparison key and an unquoted `account_ref=` hides every field after it, so the line now writes `sprint=`, `weekly=`, and `credits=` before `account_ref=`.
- **Verification:** `daemon_audit_log.test.rs` and `daemon_tick_service.test.rs::loop_audit_line_is_written_on_change_and_one_shot_always` (twenty 3 s ticks write one line; a quota change writes another; one-shot calls always write).
- **Prevention/follow-up:** Give any new per-tick log line a change or interval gate.
- **Reusable learning:** Size log lines for the worst tick rate, not the configured one; rotation by size turns log volume into lost history.
- **References:** `codex-switcher/src/distribution/daemon_audit_log.rs`, `daemon_tick_service.rs`.
