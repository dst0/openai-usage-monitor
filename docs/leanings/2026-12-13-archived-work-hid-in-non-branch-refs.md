# 2026-12-13 — Archived work hid in non-branch refs

- **Status:** Resolved
- **Task/context:** Branch and worktree cleanup during the runtime log review (`docs/specs/2026-12-13-runtime-log-review-and-improvement-plan.md`); the owner wants no archive branches: useful work merged, the rest removed.
- **Unexpected observation or failure:** `git branch -a` and `git worktree list` showed only `main` and one stale worktree, yet the local repository still held 57 archive refs: 31 `refs/archive/2026-09-27/*`, 14 `refs/cleanup-archive/*` (including the parked rollout compressor), 4 `refs/codex/snapshots/*`, 5 `refs/codex/turn-diffs/*` (Codex Desktop checkpoint trees) and `refs/tmp/pr10`, `refs/tmp/pr12`.
- **Evidence:** `git for-each-ref` listed them; GitHub held none of them (only `main` and the release tag).
- **Approaches tried:**
  - **Attempt:** Clean up from `git branch -a` alone.
    - **Outcome:** Did not work
    - **Why:** Non-branch refs keep commits alive and out of sight.
  - **Attempt:** Triage every ref against `main` before deleting: tip ancestry, `git cherry`, matching merged pull-request heads, added-line overlap, tree equality for the turn-diff trees, and the learning journal for rejected approaches.
    - **Outcome:** Worked
    - **Why:** 48 were already merged, 8 superseded by later pull requests, 1 rejected (the Monitor must not compress rollouts), 0 held unfinished useful work. All were removed with `git update-ref -d`; their names and object IDs were kept outside the repository until objects are pruned.
- **Root cause:** Earlier cleanups parked work under custom ref namespaces instead of deleting or merging it, and Codex Desktop writes its own checkpoint refs.
- **Resolution:** Only `main`, the `v0.1.0` tag and active work branches remain.
- **Verification:** `git for-each-ref` after the cleanup lists only those refs.
- **Prevention/follow-up:** Cleanup checks start from `git for-each-ref`, not `git branch`.
- **Reusable learning:** A branch list is not an inventory of unmerged work; list every ref, triage it against `main`, then merge or delete it instead of parking it under another namespace.
- **References:** `docs/leanings/2026-12-05-codex-native-rollout-compression-made-monitor-compressor-redundant.md` (the rejected compressor).
