# 2026-12-02 — The module-cache spelling hazard does not reproduce on Swift 6.1

- **Status:** Partial
- **Task/context:** Moving the required CI jobs from the retired `macos-14` image to `macos-15` (see `2026-12-02-retired-runner-image-cancelled-required-checks.md`).
- **Unexpected observation or failure:** `🍏 Swift Menu Bar App Tests` failed in `tests/swift_module_cache_path.sh` (run 46720815256). The test reported that raw reuse through another spelling compiled on Swift 6.1.2 and that the test "no longer reproduces the hazard".
- **Evidence:** Toolchain line: `swift-driver version: 1.120.5 Apple Swift version 6.1.2 (swiftlang-6.1.2.1.2 clang-1700.0.13.5)`. The control compiles a three-line `import Darwin` probe into a cache that was warmed through a symlinked spelling. That compile fails on Swift 6.4.2 locally ("is defined in both"), and it failed on Swift 5.10 on `macos-14` ("PCH was compiled with module cache path" / "missing required module 'SwiftShims'"). On Swift 6.1.2 it succeeds.
- **Approaches tried:**
  - **Attempt:** Treat any compiling control as fatal (the previous behaviour).
    - **Outcome:** Did not work
    - **Why:** It blocks the required Swift job on the only supported image, even though the helper still isolates the scripts' cache.
  - **Attempt:** Accept a compiling control only for `Apple Swift version 6.1.`, log it, and keep running the helper checks. Every other toolchain that compiles it still fails.
    - **Outcome:** Worked
    - **Why:** The alert keeps its purpose, forcing re-verification on an unknown toolchain change, while this change is documented as verified.
  - **Not tried:** An AppKit probe as a second control, and pinning Xcode with `xcode-select` so that an image update cannot decide the outcome.
- **Root cause:** The hazard depends on the toolchain. On Swift 6.4 the small probe fails with "is defined in both", and only the follow-on signal-11 crash depended on the source (`CODEX.md`). Whether Swift 6.1.2 fails with larger sources (AppKit, the installer's `codex-ui-resume.swift`) was not checked; that evidence is missing, hence `Partial`.
- **Resolution:** The test's control has a toolchain case for Swift 6.1. `CODEX.md` records the observation. The helper's separate `codex-monitor-swift-<cksum>` subdirectory stays, because it is harmless where the hazard is absent and required where it exists.
- **Verification:** The required Swift job passed on `macos-15` in run 46723093435 (head `8c47527`). It logged the Swift 6.1.2 control as known, and then the helper checks passed (`swift module cache path: ok`). Locally on Swift 6.4.2, the control still fails with the recognized signature.
- **Prevention/follow-up:** If a later image moves to a Swift version other than 6.1, the test fails again and asks for this check. Optionally, try an AppKit probe on 6.1 to see whether the hazard appears with larger modules.
- **Reusable learning:** A control that proves a hazard exists is tied to the toolchain it was observed on. When the runner image changes, re-verify it and record the toolchain-specific result. Do not delete the control or let it pass for every toolchain.
- **References:** `tests/swift_module_cache_path.sh`, `scripts/swift_module_cache.sh`, `CODEX.md` (module cache section), GitHub Actions run 46720815256.
