import AppKit
import Foundation

extension AppDelegate {
  // MARK: - General Settings & Lifecycle Actions

  internal func refreshCLIVersion() {
    DispatchQueue.global(qos: .background).async { [weak self] in
      guard self != nil else { return }
      let candidatePaths = [
        "\(NSHomeDirectory())/.local/bin/cxi",
        "\(NSHomeDirectory())/.local/bin/codex-mon",
        "/opt/homebrew/bin/cxi",
        "/usr/local/bin/cxi",
      ]
      for path in candidatePaths {
        guard FileManager.default.fileExists(atPath: path) else { continue }
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: path)
        proc.arguments = ["--version"]
        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = FileHandle.nullDevice
        do {
          try proc.run()
          proc.waitUntilExit()
          let data = pipe.fileHandleForReading.readDataToEndOfFile()
          if let str = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
            let ver = str.components(separatedBy: " ").last, !ver.isEmpty
          {
            DispatchQueue.main.async { [weak self] in
              self?.detectedCLIVersion = ver
              self?.updateCLIItemDisplay()
            }
            return
          }
        } catch {
          continue
        }
      }
    }
  }

  internal func updateCLIItemDisplay() {
    let title = VersionHelper.formatCLIStatusTitle(
      currentVersion: detectedCLIVersion,
      isUpdateAvailable: isCLIUpdateAvailable,
      availableVersion: availableCLIVersion
    )
    updateCLIItem?.title = title
  }

  @objc internal func updateCodexCLI() {
    refreshCLIVersion()
    refreshNow()
  }

  @objc internal func changeInterval(_ sender: NSMenuItem) {
    let newInterval = TimeInterval(sender.tag)
    refreshInterval = newInterval
    defaults.set(newInterval, forKey: AppDelegate.refreshIntervalKey)
    if let submenu = sender.menu {
      for item in submenu.items {
        item.state = (item.tag == sender.tag) ? .on : .off
      }
    }
    startTimer()
  }

  @objc internal func handleRestartApp() {
    client.restartCodexDesktopApp()
  }

  @objc internal func openHelpPage() {
    let langCode = LocalizationManager.shared.currentLanguage.rawValue
    // localizedHelpsHTMLURL is nil only when findHelpsHTMLURL finds no page at all.
    if let url = HelpsDocHelper.localizedHelpsHTMLURL(
      languageCode: langCode, codexHome: client.codexHome)
    {
      NSWorkspace.shared.open(url)
    }
  }

  @objc internal func handleUninstall() {
    let alert = NSAlert()
    alert.alertStyle = .critical
    alert.messageText = L10n.uninstallTitle
    alert.informativeText = L10n.uninstallMessage

    let confirmationField = ModalInputField(frame: NSRect(x: 0, y: 0, width: 280, height: 24))
    confirmationField.placeholderString = L10n.uninstallConfirm
    confirmationField.setAccessibilityLabel(L10n.uninstallConfirm)
    let purgeToggle = NSButton(
      checkboxWithTitle: L10n.uninstallPurgeData, target: nil, action: nil)
    purgeToggle.setAccessibilityLabel(L10n.uninstallPurgeData)
    let accessory = NSView(frame: NSRect(x: 0, y: 0, width: 360, height: 58))
    confirmationField.frame = NSRect(x: 0, y: 32, width: 280, height: 24)
    purgeToggle.frame = NSRect(x: 0, y: 0, width: 360, height: 24)
    accessory.addSubview(confirmationField)
    accessory.addSubview(purgeToggle)
    alert.accessoryView = accessory
    alert.addButton(withTitle: L10n.uninstallConfirm)
    alert.addButton(withTitle: L10n.cancelBtn)

    NSApp.activate(ignoringOtherApps: true)
    alert.window.initialFirstResponder = confirmationField
    let response = alert.runModal()

    guard response == .alertFirstButtonReturn else { return }
    guard confirmationField.stringValue == "UNINSTALL" else {
      showAlert(title: L10n.uninstallTitle, message: L10n.uninstallInvalid, style: .warning)
      return
    }
    launchBundledUninstaller(purgeData: purgeToggle.state == .on)
  }

  private func launchBundledUninstaller(purgeData: Bool) {
    guard let scriptURL = Bundle.main.url(forResource: "uninstall", withExtension: "sh") else {
      showAlert(title: L10n.uninstallFailedTitle, message: L10n.uninstallFailedMessage, style: .warning)
      return
    }

    do {
      let script = try Data(contentsOf: scriptURL)
      guard !script.isEmpty else {
        showAlert(title: L10n.uninstallFailedTitle, message: L10n.uninstallFailedMessage, style: .warning)
        return
      }

      // The detached uninstaller's output is discarded once the app quits, so a
      // refusal because an installer holds the install lock (exit 75) would be
      // silent. Ask first and stay open with an explanation instead.
      if AppDelegate.bundledUninstallerExitStatus(script: script, arguments: ["--check-install-lock"])
        == AppDelegate.uninstallInstallInProgressStatus
      {
        showAlert(title: L10n.uninstallTitle, message: L10n.uninstallInstallInProgress, style: .warning)
        return
      }

      let input = Pipe()
      let process = Process()
      process.executableURL = URL(fileURLWithPath: "/bin/bash")
      process.arguments = ["-s", "--", "--yes"] + (purgeData ? ["--purge-data"] : [])
      process.standardInput = input
      process.standardOutput = FileHandle.nullDevice
      process.standardError = FileHandle.nullDevice
      try process.run()

      input.fileHandleForWriting.write(script)
      input.fileHandleForWriting.closeFile()
      ownsBackgroundAutomation = false
      NSApp.terminate(nil)
    } catch {
      showAlert(title: L10n.uninstallFailedTitle, message: L10n.uninstallFailedMessage, style: .warning)
    }
  }

  /// uninstall.sh's EX_TEMPFAIL: an installer holds the install lock.
  internal static let uninstallInstallInProgressStatus: Int32 = 75

  /// Runs the bundled uninstaller script with `arguments`, feeding the script on
  /// stdin, and returns its exit status, or nil if it cannot start, is killed by
  /// a signal, or does not finish within `timeout`. Output is discarded.
  ///
  /// The script runs as the leader of its own process group. On timeout the
  /// whole group gets SIGTERM, then SIGKILL, and the call returns only after the
  /// group is gone, so a command the script was waiting on cannot outlive it.
  internal static func bundledUninstallerExitStatus(
    script: Data, arguments: [String], timeout: TimeInterval = 10
  ) -> Int32? {
    var fds: [Int32] = [-1, -1]
    guard pipe(&fds) == 0 else { return nil }
    let (readEnd, writeEnd) = (fds[0], fds[1])
    // The feeder below owns the write end once the child starts; until then it
    // is closed here. A parent copy left open would keep bash from ever seeing
    // EOF on a script whose last line has no newline.
    var writeEndOwned = true
    defer {
      close(readEnd)
      if writeEndOwned { close(writeEnd) }
    }
    // A script that exits before reading all of its input must not kill the app.
    guard fcntl(writeEnd, F_SETNOSIGPIPE, 1) == 0 else { return nil }

    var actions: posix_spawn_file_actions_t?
    var attributes: posix_spawnattr_t?
    guard posix_spawn_file_actions_init(&actions) == 0 else { return nil }
    defer { posix_spawn_file_actions_destroy(&actions) }
    guard posix_spawnattr_init(&attributes) == 0 else { return nil }
    defer { posix_spawnattr_destroy(&attributes) }
    // CLOEXEC_DEFAULT: the child gets only stdin, stdout and stderr, never the
    // app's other descriptors (including the pipe's write end).
    // SETSIGDEF/SETSIGMASK: the app's ignored or blocked signals must not make
    // the script immune to the SIGTERM below.
    let flags = Int16(
      POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_CLOEXEC_DEFAULT | POSIX_SPAWN_SETSIGDEF
        | POSIX_SPAWN_SETSIGMASK)
    var defaultSignals = sigset_t()
    var emptyMask = sigset_t()
    sigfillset(&defaultSignals)
    sigemptyset(&emptyMask)
    guard posix_spawn_file_actions_adddup2(&actions, readEnd, STDIN_FILENO) == 0,
      posix_spawnattr_setsigdefault(&attributes, &defaultSignals) == 0,
      posix_spawnattr_setsigmask(&attributes, &emptyMask) == 0,
      posix_spawn_file_actions_addopen(&actions, STDOUT_FILENO, "/dev/null", O_WRONLY, 0) == 0,
      posix_spawn_file_actions_addopen(&actions, STDERR_FILENO, "/dev/null", O_WRONLY, 0) == 0,
      posix_spawnattr_setflags(&attributes, flags) == 0,
      posix_spawnattr_setpgroup(&attributes, 0) == 0
    else { return nil }

    let argv = ["/bin/bash", "-s", "--"] + arguments
    var cArgv: [UnsafeMutablePointer<CChar>?] = argv.map { strdup($0) } + [nil]
    defer { cArgv.forEach { free($0) } }
    var pid: pid_t = 0
    guard posix_spawn(&pid, "/bin/bash", &actions, &attributes, &cArgv, environ) == 0 else {
      return nil
    }

    // Feed the script on a background queue so a script that stops reading
    // cannot stall the timeout below.
    let feeder = DispatchQueue(label: "codex-monitor.uninstall-lock-check.stdin")
    let feedEnd = writeEnd
    writeEndOwned = false
    feeder.async {
      script.withUnsafeBytes { (buffer: UnsafeRawBufferPointer) in
        var offset = 0
        while offset < buffer.count, let base = buffer.baseAddress {
          let written = write(feedEnd, base + offset, buffer.count - offset)
          if written > 0 {
            offset += written
          } else if written < 0 && errno == EINTR {
            continue
          } else {
            break
          }
        }
      }
      close(feedEnd)
    }

    let deadline = Date().addingTimeInterval(timeout)
    var status: Int32 = 0
    while true {
      let reaped = waitpid(pid, &status, WNOHANG)
      if reaped == pid { break }
      if reaped < 0 && errno != EINTR {
        terminateProcessGroup(leader: pid)
        return nil
      }
      if Date() >= deadline {
        terminateProcessGroup(leader: pid)
        return nil
      }
      usleep(10_000)
    }
    // WIFEXITED / WEXITSTATUS, which Swift does not import as functions.
    guard status & 0x7f == 0 else { return nil }
    return (status >> 8) & 0xff
  }

  /// Ends every process in the group `leader` leads and waits until none is
  /// left. SIGTERM first, then SIGKILL after at most a second. The leader is
  /// reaped only after SIGKILL is sent: until then its zombie keeps the group id
  /// from being reused, so neither signal can reach an unrelated group.
  private static func terminateProcessGroup(leader: pid_t) {
    func groupExists() -> Bool { kill(-leader, 0) == 0 || errno == EPERM }
    kill(-leader, SIGTERM)
    let graceDeadline = Date().addingTimeInterval(1)
    while Date() < graceDeadline {
      var info = siginfo_t()
      // WNOWAIT: observe the leader's exit without reaping it.
      if waitid(P_PID, id_t(leader), &info, WEXITED | WNOHANG | WNOWAIT) == 0 && info.si_pid == leader {
        break
      }
      usleep(10_000)
    }
    kill(-leader, SIGKILL)
    var status: Int32 = 0
    while waitpid(leader, &status, 0) < 0 && errno == EINTR {}
    let killDeadline = Date().addingTimeInterval(5)
    while groupExists() && Date() < killDeadline {
      usleep(10_000)
    }
  }

  @objc internal func toggleLaunchAtLogin() {
    launchAtLogin.toggle()
  }

  @objc internal func toggleStackPercentages() {
    let updated = !stacksPercentages
    defaults.set(updated, forKey: AppDelegate.stackPercentagesKey)
    stackPercentagesItem?.state = updated ? .on : .off
    if let snap = lastSnapshot {
      updateStatusBar(with: snap)
    }
  }

  @objc internal func quitApp() {
    if ownsBackgroundAutomation {
      guard client.stopBackgroundAutomation() else {
        let alert = NSAlert()
        alert.alertStyle = .critical
        alert.messageText = "Could not stop Codex automation"
        alert.informativeText =
          "Codex Monitor is staying open because its background daemon or restart worker is still active."
        alert.addButton(withTitle: "OK")
        alert.runModal()
        return
      }
      ownsBackgroundAutomation = false
    }
    NSApp.terminate(nil)
  }
}
