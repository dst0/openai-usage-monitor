# 2026-12-13 — Duplicate auto-heal merged accounts by a shared token alone

- **Status:** Resolved
- **Task/context:** P6 (one ChatGPT sign-in shared by several workspaces) in `docs/specs/2026-12-13-runtime-log-review-and-improvement-plan.md`.
- **Unexpected observation or failure:** Found by reading, before it could happen live: every `load_accounts` runs `deduplicate_accounts`, whose matcher tries a refresh-token and access-token match before any workspace check. Once two workspaces of one sign-in hold the same refresh token, the next load would have merged them into one account and lost one workspace's quota and settings.
- **Evidence:** `find_existing_account_idx` (no explicit ID) returns the first account with the same refresh token, then the same access token, ignoring the workspace; `deduplicate_accounts` merges into whatever it returns. The red test `workspaces_sharing_one_sign_in_are_never_merged` failed on `main`.
- **Approaches tried:**
  - **Attempt:** Make the matcher's token tiers skip accounts of another workspace.
    - **Outcome:** Did not work (rejected)
    - **Why:** The same matcher serves other callers whose tests pin a token match across workspaces, and it would have changed the daemon's refusal codes on the strict path.
  - **Attempt:** Offer the auto-heal only the accounts whose real workspace agrees with the incoming one.
    - **Outcome:** Worked
    - **Why:** A real workspace is part of the canonical account identity, so two different ones are never duplicates, while a legacy entry without its own workspace still merges.
- **Root cause:** Token equality was treated as proof of one account, which held only while each sign-in had one workspace.
- **Resolution:** `deduplicate_accounts` filters out candidates whose real workspace differs before matching, and leaves an entry without a workspace of its own unmerged when several workspaces hold its refresh or ID token (it cannot tell which one it duplicates).
- **Verification:** the three tests in `codex-switcher/src/setup/account_deduplication.test.rs` and `the_daemon_saves_the_binding_and_the_registry_keeps_both_workspaces`.
- **Prevention/follow-up:** None.
- **Reusable learning:** When identity rules change, check every path that merges or deduplicates records, not only the paths that bind them.
- **References:** `codex-switcher/src/setup/account_deduplication.rs`, `2026-12-13-desktop-workspace-switch-shares-one-sign-in.md`.
