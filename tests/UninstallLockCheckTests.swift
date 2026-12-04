import Foundation

// The menu asks the bundled uninstaller for the install lock before it quits.
// These scripts stand in for uninstall.sh; nothing here reads or changes the live system.
func runUninstallLockCheckTests() {
  let echoStatus = Data(
    """
    [ "$1" = "--check-install-lock" ] || exit 64
    exit 75
    """.utf8)
  assertEqual(
    AppDelegate.bundledUninstallerExitStatus(script: echoStatus, arguments: ["--check-install-lock"]),
    AppDelegate.uninstallInstallInProgressStatus,
    "the check passes its argument and reports the uninstaller's exit status")

  let free = Data("exit 0\n".utf8)
  assertEqual(
    AppDelegate.bundledUninstallerExitStatus(script: free, arguments: ["--check-install-lock"]), 0,
    "a free lock reports 0")

  let hangs = Data("sleep 30\n".utf8)
  let started = Date()
  assertTrue(
    AppDelegate.bundledUninstallerExitStatus(script: hangs, arguments: [], timeout: 0.3) == nil,
    "a check that does not finish in time reports nil")
  assertTrue(Date().timeIntervalSince(started) < 5, "the check is bounded by its timeout")

  // A timed-out check must not leave its children running: the whole process
  // group goes, including a descendant that ignores SIGTERM.
  let scratch = FileManager.default.temporaryDirectory
    .appendingPathComponent("uninstall-lock-check-\(UUID().uuidString)", isDirectory: true)
  try? FileManager.default.createDirectory(at: scratch, withIntermediateDirectories: true)
  defer { try? FileManager.default.removeItem(at: scratch) }
  for (name, child) in [("plain", "sleep 30 &"), ("ignores-term", "(trap '' TERM; exec sleep 30) &")] {
    let pidFile = scratch.appendingPathComponent(name, isDirectory: false)
    let spawnsChild = Data(
      """
      \(child)
      echo $! > "$1"
      wait
      """.utf8)
    let childStarted = Date()
    assertTrue(
      AppDelegate.bundledUninstallerExitStatus(script: spawnsChild, arguments: [pidFile.path], timeout: 0.5)
        == nil,
      "a check whose child (\(name)) outlives the timeout reports nil")
    assertTrue(Date().timeIntervalSince(childStarted) < 5, "the \(name) check is bounded")
    let written = (try? String(contentsOf: pidFile, encoding: .utf8))?
      .trimmingCharacters(in: .whitespacesAndNewlines)
    guard let text = written, let childPID = pid_t(text), childPID > 0 else {
      assertTrue(false, "the \(name) script recorded its child's pid")
      continue
    }
    errno = 0
    let alive = kill(childPID, 0) == 0 || errno == EPERM
    if alive { kill(childPID, SIGKILL) }
    assertTrue(!alive, "the \(name) child is gone once the timed-out check returns")
  }

  assertEqual(AppDelegate.uninstallInstallInProgressStatus, 75, "uninstall.sh refuses with EX_TEMPFAIL")
  let bundled = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .deletingLastPathComponent().appendingPathComponent("scripts/uninstall.sh")
  let source = (try? String(contentsOf: bundled, encoding: .utf8)) ?? ""
  assertTrue(
    source.contains("--check-install-lock) CHECK_INSTALL_LOCK=1"),
    "uninstall.sh accepts --check-install-lock")
  print("  ✅ Uninstall install-lock check verified")
}
