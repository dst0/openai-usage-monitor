# 2026-12-05 — A bare `codex` from PATH bypassed the shim

- **Status:** Resolved
- **Task/context:** Sorting a parked snapshot into useful and obsolete parts; it carried a small fix to how `codex-mon` recognises that it was started as the `codex` shim.
- **Unexpected observation or failure:** Typing `codex` in a shell did not run Codex. `~/.local/bin/codex` is a symlink to `codex-mon`, and `main` chose the shim only when `argv[0]` ended in `/codex`. A shell passes the command word as typed, so `argv[0]` was `codex` and the arguments were parsed as `cxi` commands: `codex resume <id>` ran the Monitor's recovery, and `codex exec ...` failed as an unknown subcommand.
- **Evidence:** On the installed build from `main`, `codex --version` printed `codex-mon 0.1.0`, while `~/.local/bin/codex --version` printed `codex-cli 0.173.0-alpha.4.1`. `exec -a codex ~/.local/bin/codex-mon --version` reproduced the first result.
- **Approaches tried:**
  - **Attempt:** Compare the basename of `argv[0]` with `codex`.
    - **Outcome:** Worked.
    - **Why:** It covers the bare word, a full path, and a relative path, and still rejects `codex-mon`, `cxi`, and names that only contain the word.
- **Root cause:** The check assumed `argv[0]` is a path. It is whatever the caller passed, and the earlier verification (see the 2026-09-26 bundled-CLI learning) used the full path.
- **Resolution:** `shim::shim_arguments` decides by the basename of `argv[0]` and returns the arguments for the real CLI; `main` takes them from it.
- **Verification:** `shim_invocation.test.rs`; the pull request's CI. The installed binary changes only after the next reinstall from `main`; check `codex --version` then.
- **Prevention/follow-up:** After a reinstall, verify the shim the way a user starts it: the bare command from a new shell, not the full path.
- **Reusable learning:** Decide multi-call behavior from the basename of `argv[0]`, and test the invocation spelling users type.
- **References:** `codex-switcher/src/shim.rs`, `codex-switcher/src/main.rs`, `codex-switcher/src/shim_invocation.test.rs`, `2026-09-26-chatgpt-bundled-cli-path-moved.md`.
