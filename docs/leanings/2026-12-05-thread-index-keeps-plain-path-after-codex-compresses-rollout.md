# 2026-12-05 — The thread index keeps the plain rollout path after Codex compresses the rollout

- **Status:** Resolved
- **Task/context:** Reviewing how the Monitor finds a thread's rollout now that Codex compresses cold rollouts to `rollout-*.jsonl.zst`.
- **Unexpected observation or failure:** `find_thread_rollout_path` asked `state_5.sqlite` for `rollout_path`, found that the file no longer existed, and fell back to walking the whole `sessions/` tree for any `.jsonl` whose name contained the thread ID. For a compressed thread that walk could only find nothing, or another thread's rollout: a reverted thread's file is named `rollout-<time>-<thread>_<rollout>.jsonl`, so one ID can appear in another thread's file name. `cxi resume <id>` on such a thread could start ChatGPT and then fail with "Unknown rollout state".
- **Evidence:** Counts from a read-only query of the live index on 2026-12-05: all 4,733 unarchived rows name a plain `.jsonl` path, while `sessions/` holds 501 plain and 4,268 compressed rollouts; 1,269 of 1,966 archived rows name a `.jsonl.zst` path, which the old lookup returned as if it were a readable rollout. A new test puts a compressed rollout at the indexed path and a foreign plain rollout whose name contains the same ID in another day's directory; the old lookup returns the foreign file and reports its active turn as this thread's state.
- **Approaches tried:**
  - **Attempt:** Add a check for the compressed sibling inside the existing function, as the parked snapshot did.
    - **Outcome:** Partial.
    - **Why:** It avoided the walk but still returned an indexed `.zst` path as a rollout, and gave `cxi resume` no way to tell "compressed" from "missing".
  - **Attempt:** One locator that classifies the indexed path as plain, compressed, or missing, and walks `sessions/` only when neither the indexed file nor its compressed sibling exists.
    - **Outcome:** Worked.
    - **Why:** The index is authoritative whenever what it names is on disk in either form; the walk keeps covering a rollout that moved.
- **Root cause:** The lookup predates compressed rollouts and treated "indexed path missing" as "index stale", and its fallback matched by substring.
- **Resolution:** `rollout_storage::ThreadRolloutLocator` returns `Plain`, `Compressed`, or `Missing`; `find_thread_rollout_path` returns plain files only; `CompressedResumeGuard` refuses an explicit resume of a compressed thread before Desktop is launched.
- **Verification:** `thread_rollout_locator.test.rs` (the foreign-rollout regression, indexed `.zst` path, both forms present, stale index, no index, unreadable index) and `compressed_resume_guard.test.rs`; the pull request's CI.
- **Prevention/follow-up:** A compressed rollout is never a recovery target. If the Monitor ever needs the content of a compressed rollout, that is a new design decision, not a fallback.
- **Reusable learning:** When another program changes how it stores a file, re-read every lookup that treats "not at the recorded path" as "search for it", and make the search unable to return a different object.
- **References:** `codex-switcher/src/rollout_storage/thread_rollout_locator.rs`, `codex-switcher/src/rollout_storage/compressed_resume_guard.rs`, `codex-switcher/src/switcher/thread_rollout_inspector.rs`, `2026-12-05-codex-native-rollout-compression-made-monitor-compressor-redundant.md`.
