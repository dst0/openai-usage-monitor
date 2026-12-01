# 2026-12-02 — Daemon tick failures were logged without their cause and retried on the watchdog cadence

- **Status:** Partial
- **Task/context:** Same log review as [the weekly-only watchdog learning](2026-12-02-weekly-only-watchdog-ran-full-ticks-every-3s.md).
- **Unexpected observation or failure:** `switcher.log` held 5,111 `[ERROR] [DAEMON] Daemon tick failed` lines with no cause. The cause was written only to `~/.codex/account-switcher-daemon.err`, which has no timestamps, so a failure could not be matched to its time or to the surrounding audit lines.
- **Evidence:** The stderr causes were "Active Desktop credentials could not be uniquely synchronized" (4,400, for example about 1,000 per hour on 2026-11-17 14:00–18:00 UTC), "Active credential file could not be opened safely" (694), and "Temporary accounts registry could not be created" (16, still recurring on 2026-12-01). The median gap between failures was 3.3 s, the watchdog storm cadence: these failures happen after the tick's quota refresh and status write, so each one also cost a full round of usage requests. The stale-journal failures in [the 2026-10-03 learning](2026-10-03-stale-auth-commit-journal-blocked-switching.md) (about 16,000) reached the tick the same way: the journal gate runs before the distribution backoff and returns an error, which ends the tick.
- **Approaches tried:**
  - **Attempt:** Extend the distribution backoff to journal-gate and sync failures.
    - **Outcome:** Rejected.
    - **Why:** The sync failures happen before distribution, and the backoff is keyed on a distribution plan that does not exist yet. A tick-level reporter covers every cause in one place.
  - **Attempt:** A `DaemonTickFailureReporter` that logs the sanitized cause once, a count every 10 minutes while it repeats, a line when the cause changes or ticks recover, and holds the depleted-account wake after two identical failures (a newly blocked task can still wake weekly reset, which may already have run before a distribution-stage failure); the same lines go to stderr with an RFC 3339 timestamp.
    - **Outcome:** Worked in tests.
    - **Why:** One identical failure costs one poll-interval tick instead of one tick every few seconds, and the log names the cause with its time.
- **Root cause:** The loop logged a fixed string to the timestamped log and the variable cause to the untimestamped stream, and nothing distinguished a persistent failure from a transient one.
- **Resolution:** `codex-switcher/src/distribution/daemon_tick_failure_reporter.rs`, called from `DaemonLoopPacer::tick_finished`, written by `DaemonLoopService`.
- **Verification:** `daemon_tick_failure_reporter.test.rs` replays an hour of 4 s identical failures (at most 6 lines, the first summary counting 150 unlogged repeats), cause changes, recovery, and sanitization of a bearer token in the cause. `daemon_loop_pacer.test.rs::a_repeating_failure_holds_the_depleted_wake_but_not_a_new_blocked_task` proves the hold. The root causes of the three failures are not investigated here; the redaction and storage error messages belong to other changes.
- **Prevention/follow-up:** The `codex` wrapper's automatic preflight (`shim.rs`, `AutomaticDistributionSource::WrapperPreflight`) runs in its own process per command and is still unthrottled; throttling it needs persistent state with the uninstall and staging rules, so it stays a separate change.
- **Reusable learning:** Log a failure's cause where its timestamp is, collapse identical repeats, and let a repeating failure slow the loop that keeps hitting it.
- **References:** `codex-switcher/src/distribution/daemon_tick_failure_reporter.rs`, `daemon_loop_service.rs`, `daemon_watchdog.rs`.
