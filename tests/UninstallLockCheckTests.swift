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
  // group goes, including a descendant that ignores SIGTERM. Each child holds
  // the write end of a FIFO the test reads, so "gone" is proven by EOF after the
  // byte it wrote, never by probing a pid that may have been reused.
  let scratch = FileManager.default.temporaryDirectory
    .appendingPathComponent("uninstall-lock-check-\(UUID().uuidString)", isDirectory: true)
  try? FileManager.default.createDirectory(at: scratch, withIntermediateDirectories: true)
  defer { try? FileManager.default.removeItem(at: scratch) }
  let checkTimeout: TimeInterval = 5
  for (name, prefix) in [("plain", ""), ("ignores-term", "trap '' TERM; ")] {
    let fifo = scratch.appendingPathComponent(name, isDirectory: false).path
    guard mkfifo(fifo, 0o600) == 0 else {
      assertTrue(false, "the \(name) FIFO was created")
      continue
    }
    // Opened before the child, nonblocking, so the child's open never waits.
    let reader = open(fifo, O_RDONLY | O_NONBLOCK)
    guard reader >= 0 else {
      assertTrue(false, "the \(name) FIFO opened for reading")
      continue
    }
    defer { close(reader) }
    let spawnsChild = Data(
      """
      (\(prefix)printf x; exec sleep 30) > "$1" &
      wait
      """.utf8)
    let started = Date()
    assertTrue(
      AppDelegate.bundledUninstallerExitStatus(
        script: spawnsChild, arguments: [fifo], timeout: checkTimeout) == nil,
      "a check whose child (\(name)) outlives the timeout reports nil")
    // Timeout, one second of grace, at most five seconds for the group, slack.
    assertTrue(Date().timeIntervalSince(started) < checkTimeout + 9, "the \(name) check is bounded")
    var received = [UInt8]()
    var sawEOF = false
    var byte: UInt8 = 0
    while true {
      let count = read(reader, &byte, 1)
      if count == 1 { received.append(byte); continue }
      if count == 0 { sawEOF = true }
      if count < 0 && errno == EINTR { continue }
      break
    }
    assertEqual(received, Array("x".utf8), "the \(name) child started before the timeout")
    assertTrue(sawEOF, "the \(name) child is gone, with its pipe closed, once the timed-out check returns")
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
