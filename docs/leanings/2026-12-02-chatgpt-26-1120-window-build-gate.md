# 2026-12-02 — ChatGPT 26.1120.50957 refused by the window helper's build gate

- **Status:** Partial
- **Task/context:** Re-inspect the installed ChatGPT Desktop before extending the window-task helper's exact build allowlist (follows `2026-10-03-chatgpt-update-invalidated-window-build-gate.md`).
- **Unexpected observation or failure:** The installed app was 26.1120.50957 (build 30866), so every window-task command (probe, snapshot, restore, rehearsal) failed with `DESKTOP_VERSION_UNVERIFIED`.
- **Evidence:** Read-only inspection of `app.asar` (extracted JS only, no launch, no clipboard) showed: bundle id `com.openai.codex`, URL scheme `codex`; `copyDeeplink` still defaults to `CmdOrCtrl+Alt+L` (hidden menu item, accelerator works when hidden) and sends `copy-deeplink` to the focused window; overrides still come from `keybindings.json` entries `{command, key|null, version?}`; thread links go through `getOrCreateNavigationWindow`, which picks the most recently active primary window; File > New Window is inserted only when `multiWindow` is on. One process model (Electron main).
- **Approaches tried:**
  - **Attempt:** Accept any `26.1120.*` version.
    - **Outcome:** Did not use.
    - **Why:** Same reasoning as before; an exact pin keeps unknown builds failing closed.
  - **Attempt:** Allowlist the exact version and build.
    - **Outcome:** Worked in the build-gate test; near-version and cross-pair cases stay rejected.
- **Root cause:** The exact build gate is stale after every ChatGPT update by design.
- **Resolution:** Add 26.1120.50957/30866 and update the docs that list inspected builds.
- **Verification:** `tests/CodexWindowTaskProbeTests.swift`. Static inspection only; no installed multiwindow rehearsal has run.
- **Prevention/follow-up:** The keymap entry may now carry an optional `version` field; the helper's strict `{command, key}` shape check refuses such a file, and `key: null` too (fail closed; documented in CODEX.md and the keymap service comment, not covered by a new test). Cold-task thread-read behavior was not re-inspected. Run `cxi window rehearse-task-restore --allow-focus-and-clipboard` after reinstalling.
- **Reusable learning:** Each ChatGPT update needs a fresh read-only inspection of the four routing facts before the pin moves.
- **References:** `2026-10-03-chatgpt-update-invalidated-window-build-gate.md`, `scripts/CodexWindowTaskProbeValidation.swift`, `tests/CodexWindowTaskProbeTests.swift`, `CODEX.md`.
