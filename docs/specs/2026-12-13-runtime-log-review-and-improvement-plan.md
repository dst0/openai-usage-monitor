# 2026-12-13 — Runtime log review and improvement plan

Status: in progress. Items marked **This change** ship in the pull request that
adds this file; the rest are the prioritized backlog with acceptance criteria.

Progress (2026-12-13):

- P1, P2, P2b and P3 merged in #60 (`da0cffb`) and installed; the live daemon
  writes `[AUDIT] Active sprint=... weekly=... multiplier=...`.
- A vulnerability sweep found 10 RustSec advisories in `Cargo.lock`; #61
  (`52be7c5`) patched them and added a required `cargo audit` step.
- Cleanup: 57 archived refs triaged and deleted
  (`docs/leanings/2026-12-13-archived-work-hid-in-non-branch-refs.md`); the
  stale 2026-09-12 checkout copy and an old `codex-mon` binary removed.
- P5: #62 names an absent Desktop IPC router at once and marks owner-routed
  recovery unavailable on such builds; #63 names the Codex CLI's managed
  app-server daemon after a switch. The window-helper allowlist for 26.1209 and
  the live switch check are blocked (see P5 below).

## Scope and sources

The review covers every Monitor log kept on the owner's Mac on 2026-12-13
(about 60,000 lines, 2026-11-12 to 2026-12-12):

- `~/.codex/log/switcher.log` and its nine Brotli archives (rotation keeps at
  most 20 × 512 KB);
- `~/.codex/account-switcher-daemon.err` and `.log` (launchd stderr/stdout);
- crash reports for `cxi`, `codex-mon`, `Codex Monitor`, `codex-window*`,
  `codex-notifier*`, `codex-recovery*` in `~/Library/Logs/DiagnosticReports`
  (none exist);
- the learning journal (`docs/leanings/`, 46 Partial and 3 Open entries) and
  the CI history of `main` (green since 2026-12-02).

The installed build at the time was `main` 1f85562 (#59), installed
2026-12-05. Counts below are sanitized; no account, email, or task identifier
is recorded here.

## Findings, by frequency and impact

| # | Finding | Frequency | Builds | Impact | State |
| --- | --- | --- | --- | --- | --- |
| F1 | `Active Desktop credentials could not be uniquely synchronized` fails the daemon tick | ≈4,400 failed ticks before 2026-12-05; ≈530 on the current build in four streaks (longest 37 h, 2026-12-07 to 12-09) | all | High: while it lasts the tick skips the audit line, weekly auto-reset and automatic distribution; the status file cannot attribute CLI quota. The message names no cause, so the streaks cannot be explained from the logs. | **This change** names the cause (P1) |
| F2 | Watchdog tick storm (`Immediate quota exhaustion or blocked thread detected`) | 21,943 lines 2026-11-17 to 12-04 (11,299 on one day) | before #56 | High (one usage request per account per tick) | Fixed by #56; 0 since the 2026-12-05 install, replaced by 20 justified `Immediate tick: task blocked by quota` lines in 8 days |
| F3 | `Daemon tick failed` with no cause | 5,117 | before #55/#56 | Medium (undiagnosable) | Fixed by #55/#56; current lines carry the cause and a 10-minute count |
| F4 | `Active credential file is missing` / `could not be opened safely` | 13 on the current build, 699 before | all | Low: a Desktop sign-out between sign-ins; each streak ends within one or two ticks | Accepted as correct fail-closed behavior; named by #55 |
| F5 | `Temporary accounts registry could not be created (ENOSPC)` | 2 streaks on 2026-12-07, 16 lines before | all | Low for the Monitor (the disk was full) | Environment; the daemon recovered without help |
| F6 | `RECOVERY_FAILED thread=<ref>` with no reason (14 tasks; one run 0 of 13 verified on 2026-12-04) | 14 | before 2026-12-05 | Medium: failed recoveries cannot be explained | **This change** puts the reason before the task reference (P3) |
| F7 | `[AUDIT] Active sprint=2000.0% weekly=2000.0%` | every audit line of a multiplier account | all | Low: the line printed stored capacity (percent × plan multiplier) as a percent | **This change** (P2) |
| F8 | `DEFERRED_RECOVERY_PROBE_FAILED reason=Rollout changed during manifest pruning` | 1 | before 2026-12-05 | Low: correct fail-closed retention of the checkpoint | No change |
| F10 | `cxi status` shows a 0.2 multiplier as `0x` | every free account row | all | Low: wrong value on screen | **This change** (`plan_label`) |
| F11 | ChatGPT 26.1209.22210 (installed 2026-12-12) listens on no `~/.codex/ipc/ipc.sock` router, and its bundles contain none of the IPC methods recovery uses (`thread-owner-discovery`, `thread-follower-start-turn`, `thread-follower-set-queued-follow-ups-state`); tasks run in the Desktop's bundled `codex app-server` over stdio, which no outside client can reach (the separate long-lived `app-server-daemon` is the Codex CLI's managed daemon, not Desktop's) | live check 2026-12-13 | external | High: owner discovery, IPC dispatch and the window restore that waits for IPC cannot work on this build | Investigation and port tracked separately (P5) |
| F9 | Stale artifacts: `~/.local/bin/codex-mon.pre-session-safety-20260911`, a 2026-09-12 full-copy backup of the checkout, and one archive branch | — | — | Low (disk, confusion) | Cleanup (outside the repository) |

## Plan

### P1 — Name the binding refusal (F1). **This change.**

Acceptance criteria:

1. `DaemonAccountSyncService::binding_refusal` returns a
   `DesktopBindingRefusal` for every rule that keeps the live `auth.json` from
   being the registry's active account with exactly those tokens, and `None`
   otherwise; `active_auth_matches_registry` is its negation (no behavior
   change).
2. `try_sync_active_tokens` returns the refusing rule instead of a bare `false`
   (auth mode, blank token, unusable or conflicting email claims, a token saved
   under several or another account, a rotation without email and workspace
   proof, a saved identity that differs, an unknown account without an email).
3. The tick error reads `Active Desktop credentials could not be uniquely
   synchronized (reason=<code>)`, using the sync's own refusal when it refused,
   and `verify_live_active_binding` reads `... not bound to one registry account
   (reason=<code>)`. Codes never contain an identity.
4. Tests cover every code, and one passes the real line through
   `LogRedactionService::sanitize_text` and keeps the reason.

### P2 — Report window percent in the audit line (F7). **This change.**

The line divides the stored capacity by `effective_multiplier()` and adds
`multiplier=`: `sprint=100.0% weekly=50.0% multiplier=20 credits=0`. A test
fails on the old code with exactly the logged symptom (`sprint=2000.0%`).

### P2b — Show fractional multipliers in `cxi status` (F10). **This change.**

`plan_label` prints the multiplier's shortest form (`0.2x`, `2.5x`, `20x`)
instead of rounding it to an integer.

### P3 — Keep recovery reasons through redaction (F6). **This change.**

`RecoveryLogLine` builds `RECOVERY_FAILED`, `RECOVERY_SKIPPED`,
`DEFERRED_RECOVERY_UNVERIFIED`, and `RECOVERY_DEFERRED_TARGET_CLAIMED` with the
reason first and `thread=` last, as AGENTS.md requires of every log call site.
A test shows the old order loses the reason after a task ID that is not a UUID,
and the new lines keep it for UUID and malformed IDs alike.

### P4 — Post-install log watch. After the reinstall.

After reinstalling from `main`, watch `switcher.log` and the daemon's stderr
for at least one full Desktop sign-in change and several hours of polling:

- no `Immediate quota exhaustion` storm and no cause-less `Daemon tick failed`;
- every binding failure carries `(reason=...)`, and a streak that lasts more
  than one tick is explained by its code;
- audit percentages are at most 100.

### P5 — ChatGPT 26.1209 dropped the Desktop IPC router (F11)

Static inspection of 26.1209.22210/38863 found the window facts the helper
relies on unchanged (Copy deeplink default, keymap shape, primary-window
navigation, New Window behind `multiWindow`), but the Desktop IPC router and
its method names are gone, and a running Desktop refuses connections on
`~/.codex/ipc/ipc.sock`. New: `codex://threads/wake/<id>` resumes a task with
queued follow-ups through the app server without a window, and the app server
runs as a separate daemon that outlives the Desktop.

Acceptance criteria for the follow-up:

1. Recovery and the switch preflight report a named, immediate failure when no
   router answers, instead of waiting out the 90-second IPC startup.
2. A switch with no recovery targets is verified live on this build,
   including which account the app-server daemon uses afterwards.
3. Either a supported owner-discovery and dispatch path on the new
   architecture is proven live, or recovery stays explicitly unavailable on
   builds without the router, and the window-helper allowlist is extended only
   together with a passing live rehearsal.

Results (2026-12-13):

1. Done in #62: a missing or refusing socket, once ChatGPT's main process has
   run for 90 seconds, is `DESKTOP_IPC_ROUTER_ABSENT`. Live on 26.1209,
   `recovery-preflight` fails in 0.84 s (the previous build waited 30 s).
2. Blocked. `cxi switch` refused before any change with `Active Desktop tokens
   match a different saved account`, and the daemon has logged
   `reason=saved_identity_differs` since the reinstall: the live `auth.json`
   belongs to a different saved account than the registry's active one. The
   registry needs the owner's re-login or reconciliation first. Which account
   the CLI daemon keeps after a switch is now reported by #63
   (`APP_SERVER_DAEMON_ON_PREVIOUS_ACCOUNT`); the open-source Codex shows it
   keeps the previous account until `codex app-server daemon restart`.
3. Recovery stays unavailable on builds without the router (#62, documented).
   No supported owner-discovery path exists: Desktop's app-server has no
   outside listener, and `codex://threads/wake/<id>` covers only tasks with
   queued follow-ups and reports nothing back. The allowlist was not extended:
   the live rehearsal failed
   (`docs/leanings/2026-12-13-window-rehearsal-blocked-on-macos-27-3-focus-query.md`).

### Backlog (from the learning journal; class a = code work possible now)

| Priority | Item | Size | Source |
| --- | --- | --- | --- |
| B1 | Throttle the `codex` wrapper's automatic preflight with persistent state that follows the uninstall and staging rules | M | launchd-window-guard learning, 2026-12-02 tick-failure learning |
| B2 | Give every remaining pre-signal distribution failure a named phase so the backoff keys correctly | S–M | launchd-window-guard learning |
| B3 | Log which deferred-binding component mismatched, without identities (done: `BindingMismatch` codes in dispatch and run-start refusals) | S | stale-deferred-binding learning |
| B4 | Test the Copy deeplink keymap `version` refusal (done: `version: 1` accepted, other values refused, `2026-12-13-keymap-version-field-and-null-key-docs.md`) | S | 2026-12-02 build-gate learning |
| B5 | Close the CI cargo-scan known misses (aliases, `bash -c`, runtime-built commands) | M | cargo-scan learning |

Everything else Partial waits on live or installed-app evidence (cold-task
mounting, TCC grants in launchd context, multiwindow rehearsal, new ChatGPT
builds) or on Desktop limits; automatic switching stays disabled until that
evidence exists.

## Manual pass on the installed build

Walk each flow after reinstalling from `main` and record defects:

1. Install (`scripts/install.sh`), signatures, daemon start and stop through
   launchd, Menu Bar app start.
2. Usage polling: `cxi status`, status file, menu bar values, audit line.
3. Limit warnings and quota-blocked task detection.
4. Manual switch (`cxi switch`) with and without a Desktop restart; automatic
   switching only with the owner's consent (it is disabled by default).
5. Window and task restore: `cxi window probe-tasks` and
   `cxi window rehearse-task-restore --allow-focus-and-clipboard` (takes focus
   and the clipboard: run only after the owner agrees).
6. Notifier and recovery banner.
7. `cxi resume`, `cxi sessions`, `cxi config`, and the uninstall dry run.
