# 2026-12-13 — Daemon binding refusal gave no cause

- **Status:** Partial
- **Task/context:** Review of every Monitor log on the owner's Mac (2026-11-12 to 2026-12-12) for the runtime improvement plan in `docs/specs/2026-12-13-runtime-log-review-and-improvement-plan.md`.
- **Unexpected observation or failure:** The daemon tick failed with `Active Desktop credentials could not be uniquely synchronized` about 4,400 times on older builds and about 530 times on the installed `main` build, in streaks of up to 37 hours. Each streak ended only when the Desktop sign-in changed (a sign-out, then another account).
- **Evidence:** Sanitized counts from `switcher.log`, its archives, and the daemon's stderr. The live `auth.json` and the registry at review time bound cleanly; the credentials present during the streaks had already been replaced, so the refusing rule could not be reconstructed. One message covered eight distinct refusals in `DaemonAccountSyncService` (auth mode, blank token, email claims, token saved under several or another account, rotation without email and workspace proof, saved identity, unknown account without email) and five more in the binding check.
- **Approaches tried:**
  - **Attempt:** Reconstruct the cause from the logs, Codex's own log database, and shell history.
    - **Outcome:** Did not work
    - **Why:** The message carries no rule, Codex's log database keeps one day, and the Desktop credentials were overwritten by later sign-ins.
  - **Attempt:** Name the refusing rule in the error as `(reason=<code>)` through a `DesktopBindingRefusal` enum.
    - **Outcome:** Worked
    - **Why:** Each code names a check, not an identity, so it survives log redaction and the failure reporter treats a changed code as a changed cause.
- **Root cause:** Unknown for the observed streaks. Leading hypotheses: a sign-in in a non-ChatGPT auth mode (for example an API key) or a Desktop token rotation without the email and workspace claims that prove which saved account it belongs to. Missing evidence: the reason code of the next streak.
- **Resolution:** The tick error and `verify_live_active_binding` now end with `(reason=<code>)`; the sync reports its own refusal before the binding check it left failing.
- **Verification:** `binding_refusal_names_each_live_auth_cause`, `sync_refusal_names_why_desktop_tokens_were_not_saved`, and `tick_error_carries_refusal_reason_through_log_redaction` in `codex-switcher/src/distribution/daemon_account_sync_service.test.rs`.
- **Prevention/follow-up:** After the reinstall, read the reason code of the next binding streak and add a linked learning with the confirmed cause.
- **Reusable learning:** A fail-closed check with several rules must say which rule refused, in a code free of identities, or its failures cannot be explained after the inputs change.
- **References:** `codex-switcher/src/distribution/desktop_binding_refusal.rs`, `codex-switcher/src/distribution/daemon_account_sync_service.rs`.
