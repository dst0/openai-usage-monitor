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
  app-server daemon after a switch. The live switch check is blocked (see P5
  below). The window-helper allowlist now holds 26.1209.41427/40556, whose
  live rehearsal passed on 2026-12-14.
- P6: the F1 binding streaks come from Desktop 26.1209 switching workspaces
  inside one sign-in; fixed in #68 (`5178ae1`) and installed, see P6 below.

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
| F1 | `Active Desktop credentials could not be uniquely synchronized` fails the daemon tick | ≈4,400 failed ticks before 2026-12-05; ≈530 on the current build in four streaks (longest 37 h, 2026-12-07 to 12-09) | all | High: while it lasts the tick skips the audit line, weekly auto-reset and automatic distribution; the status file cannot attribute CLI quota. The message names no cause, so the streaks cannot be explained from the logs. | **This change** names the cause (P1); root cause and fix in P6 |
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
   Update 2026-12-14: ChatGPT had updated itself to 26.1209.41427 (40556).
   After three helper fixes (a per-app focus witness on macOS 27.3, window
   inventory by chat title, and a bounded wait for a closed window's
   WindowServer record) the probe and the rehearsal passed live with one
   window, and the allowlist holds that build only; 26.1209.22210/38863 was
   never rehearsed
   (`docs/leanings/2026-12-14-window-rehearsal-passes-on-macos-27-3-and-chatgpt-26-1209.md`).

### P6 — One ChatGPT sign-in shared by several workspaces (F1 root cause)

Live evidence, 2026-12-13 (sanitized). ChatGPT Desktop 26.1209 switched the
selected workspace inside one sign-in. The live `auth.json` then held:
`tokens.account_id` and the access token's workspace claim and plan naming the
owner's Plus workspace; an ID token still naming the Team workspace of the same
email (not refreshed); the refresh token saved under the registry's Team
account; and two new token fields, `login_owner_id` (equal to the Team
account's) and `oauth_provenance`. The registry's Plus account of that email
held tokens from an earlier, separate sign-in with another `login_owner_id`.
`DaemonAccountSyncService` matched the refresh token to the Team account and
refused every tick with `reason=saved_identity_differs`; `cxi switch` refused
with `Active Desktop tokens match a different saved account`. The 2026-12-07
to 12-11 streaks very likely had the same cause.

How Desktop switches workspaces (static inspection of 26.1209.22210, read-only,
nothing launched): the renderer calls the bundled app-server's
`accountSession/switch` with `{sessionId, accountId, allowBrowserLogin}`;
`accountSession/list` returns `{activeSessionId, sessions:[{sessionId,userId}]}`.
The app-server's `account_processor::workspace_switching` exchanges the
session's credentials for the selected `workspace_id`, checks that the result
names the same user and workspace ("Workspace exchange returned a different user
or workspace"), refuses while tasks run ("Some threads are still running; retry
the workspace switch"), may require a browser sign-in for some workspaces, and
then rewrites `auth.json`. The refresh token was not rotated by the exchange
(the live refresh token still equals the one saved before the switch) and the ID
token was not reissued. The Monitor cannot reach that app-server (stdio only,
see F11), and the exchange endpoint is undocumented.

Terms used below:

- **Selected workspace:** `tokens.account_id`, nonblank and not `default`,
  confirmed only when the access token's `chatgpt_account_id` claim names the
  same workspace. A claim naming another workspace is a conflict.
- **Sign-in group:** the live tokens carry a nonblank `login_owner_id`, and the
  saved accounts of the same real email whose tokens carry the same
  `login_owner_id`, or carry none but share the live refresh or ID token. A
  saved `login_owner_id` that differs, or a saved access token whose user claim
  differs from the live one, keeps an account out.

Acceptance criteria:

1. The daemon binds the live sign-in to the saved account of its selected
   workspace (same email; that account may hold an older sign-in of the same
   email, which the live tokens replace, as the existing re-login rule with
   email and workspace proof already does) and makes it active. If no account
   exists for that workspace, it is saved as a new account. The access token's
   plan claim, not the stale ID token's, sets the plan.
2. The live refresh or ID token may also be saved under other workspaces of the
   same sign-in group. Anywhere else it still refuses: another email
   (`token_saved_under_other_account`), another `login_owner_id`
   (`login_owner_differs`), a selected workspace that the access token
   contradicts (`workspace_claims_conflict`, for every live token, with or
   without `login_owner_id`), the live access token saved under another
   workspace, a second saved account of the selected workspace sharing the
   sign-in's token, and live tokens without `login_owner_id` keep the earlier
   strict rule.
3. Whenever the live tokens are saved (daemon tick, switch and distribution
   handoffs), every other account of the sign-in group receives the live
   refresh token, so no stale copy of a single-use refresh token remains to be
   written back into `auth.json` later, and the sign-in's `login_owner_id`
   where it had none, so the link survives the next rotation. Each keeps its
   own access token, ID token, and workspace.
4. The registry's duplicate auto-heal never merges two accounts whose real
   workspaces differ, even when they share a refresh token, nor an entry
   without a workspace into one of several workspaces holding its token.
5. `cxi switch` and distribution refuse, before any change, to move between two
   workspaces of one sign-in group, naming the fix: switch the workspace in
   ChatGPT; the Monitor follows the selected workspace. Automatic distribution
   records it as the pre-signal phase `same_sign_in_workspace`, so its backoff
   applies, and its candidates skip other workspaces of the Desktop's and the
   CLI's sign-in. The refusal names no account. Switching from or to another
   sign-in is unchanged.
6. Tests cover the live shape (bind, plan, rotation to every group member,
   switch back, new workspace, auto-heal) and each refusal above; the AGENTS.md
   invariant on accounts sharing an email states this exception.

Results (2026-12-13):

1. #68 merged as `5178ae1` on fully green CI at its exact head. Its tests were
   pushed first: 19 of them failed on the previous code.
2. Reinstalled from `main` `5178ae1` at 05:34 UTC; app and CLI signatures
   verify, and `codex-switcher/target` was cleaned afterwards.
3. Live, before the reinstall, the old build's last streak (37 failed ticks)
   had ended at 05:14 UTC because Desktop had moved its sign-in back to the
   Team workspace. Since the reinstall the daemon has logged no failed tick
   and no `saved_identity_differs`. The status file names the active account
   with CLI attribution, and the registry still holds all six accounts. The
   live tokens carry `login_owner_id` and an access token that confirms the
   workspace, so every tick now goes through `SharedSignIn`.
4. The workspace-switched shape itself is covered by tests. It was not live
   again after the reinstall, so the next workspace switch in ChatGPT still
   needs watching: the daemon should make the selected workspace active
   without a failed tick.

### P7 — Keep the daemon's memory peak under its 5 MB budget (F12)

F12, found in the 8-day post-install watch (2026-12-13 to 2026-12-21): the
installed daemon sat at 4,800 KB (`footprint`, `phys_footprint`), rose to
5,088 KB during polls, and had peaked at 5,552 KB. Only 127 KB of its heap
was live; 3 MB were freed pages that macOS keeps in the footprint (97 %
fragmentation), so the footprint is the high-water mark of the largest
burst. Offline measurements of the installed binary on a synthetic home
(no network, same `footprint` method) named the bursts:

| Burst | Peak |
| --- | --- |
| idle daemon | 2,672 KB |
| 30 rollout tails of 128 KiB (watchdog probe every 2 s) | 3,456 KB |
| the same tails escalated to 512 KiB | 4,896 KB |
| rotating a 512 KiB log | 7,120 KB |

The tail read grew its buffer by doubling, copied every line into its own
`String`, and kept the 128 KiB tail alive during the 512 KiB read; 21 of the
owner's 30 recent rollouts are larger than 512 KiB. Rotation read the whole
log into memory and compressed it with a 4 MiB window; the Q6 compressor
itself costs about 1.3 MB plus 2.7 bytes per byte of log.
`malloc_zone_pressure_relief` released nothing on macOS 27.3, so giving
memory back is not an option.

Acceptance criteria:

1. A rollout tail is one buffer of exactly its size with borrowed lines
   (`RolloutTail`), and the short tail is dropped before the extended read;
   a test bounds the extended read's heap peak below 640 KiB (red before).
2. Rotation streams the log into the archive through Brotli Q6 with a
   128 KiB window, at 128 KiB logs and 80 archives (the same 10 MiB of
   history); a test bounds its heap peak below 4 MiB and checks the archive
   decompresses to the exact log (red before).
3. The watchdog probe starts one `sqlite3` per probe instead of 31 (the
   recent-threads query already filters archived and subagent tasks).
4. After installing from `main`, the same offline measurement and the live
   daemon's `phys_footprint_peak` stay under 5,000,000 bytes.

Result after #71 (installed 2026-12-21, same methods): the tail bursts fell
(30 tails of 128 KiB 3,456 → 3,200 KB; escalated to 512 KiB 4,896 →
3,808 KB) and the live daemon idles at 4,160–4,272 KB instead of 4,800 KB.
Rotation did not: rotating a 140 KiB log still peaked at 5,728 KB, because
the Q6 hasher's 2 MiB is filled by any log over a few KiB (the "2.7 bytes per
byte" estimate was wrong), and the live daemon reached 9,680 KB at its first
start after the install, when it rotated the old 490 KB and 464 KB logs.

5. The daemon never compresses: `DaemonLogRotationService` compares log
   sizes and starts `codex-mon monitor-logs --rotate` as a child, which
   rotates with Brotli Q5 (the same size as Q6 on Monitor logs, 1 MiB less
   hasher). The daemon's footprint and the child's peak both stay under
   5,000,000 bytes.

Result after #72 (installed 2026-12-22 from `main` 96fb50d, same methods;
done):

| Measurement | Before #71 | After #71 | After #72 |
| --- | --- | --- | --- |
| Offline daemon, idle | 2,672 KB | 2,688 KB | 2,656 KB |
| Offline daemon, 30 tails of 128 KiB | 3,456 KB | 3,200 KB | 3,120 KB |
| Offline daemon, tails escalated to 512 KiB | 4,896 KB | 3,808 KB | 3,856 KB |
| Offline daemon rotating a 545 KiB log | 7,120 KB | 6,000 KB | 2,592 KB |
| Offline daemon rotating a 140 KiB log | — | 5,728 KB | 2,592 KB |
| Rotation child (`/usr/bin/time -l`), 140 KiB / 545 KiB / 1.6 MiB log | — | — | 4,176 / 4,352 / 4,464 KB |
| Live daemon over about 4 minutes, current | 4,800–5,088 KB | 4,160–9,616 KB | 3,008–4,032 KB |
| Live daemon `phys_footprint_peak` | 5,552 KB | 9,680 KB | 4,080 KB |

Every value after #72 is under 5,000,000 bytes (4,882 KiB). The 1.6 MiB
archive decompresses to the original byte count.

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
