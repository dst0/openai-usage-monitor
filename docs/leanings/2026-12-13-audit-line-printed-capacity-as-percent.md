# 2026-12-13 — Audit line printed capacity as a percent

- **Status:** Resolved
- **Task/context:** Runtime log review for `docs/specs/2026-12-13-runtime-log-review-and-improvement-plan.md`.
- **Unexpected observation or failure:** The daemon logged `[AUDIT] Active sprint=2000.0% weekly=2000.0%` for an account with a manual plan multiplier of 20, counting down in steps of 20.
- **Evidence:** `quota.rs` stores `last_primary_percentage` and `last_weekly_percentage` as the window's remaining percent times `effective_multiplier()` (capacity, used by the tank bars and switch ordering). `log_active_audit` printed the stored values with a `%` sign.
- **Approaches tried:**
  - **Attempt:** Store raw percentages instead.
    - **Outcome:** Did not work
    - **Why:** Switch ordering, the status file, and the menu bar read the stored capacity; changing the stored unit would touch every consumer for a log fix.
  - **Attempt:** Divide by the effective multiplier in the audit line and print the multiplier beside it.
    - **Outcome:** Worked
    - **Why:** The line now matches its labels and still lets the reader recover capacity.
- **Root cause:** The audit line reused the stored capacity fields without converting units.
- **Resolution:** `sprint=100.0% weekly=50.0% multiplier=20 credits=0 account_ref=...`.
- **Verification:** `audit_line_reports_window_percent_and_multiplier_not_capacity` fails on the old code with the production line and passes now.
- **Prevention/follow-up:** None.
- **Reusable learning:** A value printed with a unit must be converted to that unit at the print site; stored fields named `percentage` here hold capacity.
- **References:** `codex-switcher/src/distribution/daemon_tick_service.rs`, `codex-switcher/src/quota.rs`.
