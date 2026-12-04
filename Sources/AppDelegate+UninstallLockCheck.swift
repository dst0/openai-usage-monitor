import Foundation

/// The menu's install-lock check: asks the bundled uninstaller whether an
/// installer holds the install lock before the app quits to run it.
extension AppDelegate {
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
}
