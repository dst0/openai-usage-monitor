import ApplicationServices

/// What the system-wide `kAXFocusedApplicationAttribute` query returned: the
/// focused application's process, or the error. A success whose value is not
/// an application element is reported as `.failed(.failure)`.
enum SystemWideFocusAnswer: Equatable {
  case application(Int32)
  case failed(AXError)
}

/// The independent reads that decide which application has keyboard focus.
/// `SystemWindowTaskProbe` reads them live; tests script them.
protocol FrontmostApplicationWitnesses {
  /// The system-wide element's focused application, read live from the
  /// Accessibility server.
  func systemWideFocusedApplication() -> SystemWideFocusAnswer
  /// Whether this login session owns the console and its screen is not
  /// locked. `noValue` also means that no app has focus, as behind the lock
  /// screen or after a fast user switch.
  func sessionIsUnlockedOnConsole() -> Bool
  /// The owner of the frontmost on-screen window that a regular (Dock)
  /// application has in WindowServer's normal window layer (layer 0), or nil
  /// when the list cannot be read.
  func windowServerFrontmostOwner() -> Int32?
  /// True only when the application's own Accessibility element reads
  /// `AXFrontmost` as a boolean true.
  func reportsItselfFrontmost(_ application: Int32) -> Bool
}

/// On macOS 27.3 the system-wide focused-application query has no answer for
/// any frontmost app, from an interactive session and from launchd alike:
/// `cannotComplete` without a messaging timeout, `noValue` with one. Only
/// these two codes fall back; every other error (`apiDisabled` above all)
/// still fails closed.
let systemWideFocusUnanswered: [AXError] = [.cannotComplete, .noValue]

/// The frontmost application, or nil when it cannot be proven. A system-wide
/// answer naming a process is used as it is. When that query has no answer
/// and the session is unlocked on the console, the regular
/// application that owns WindowServer's front normal-layer window counts only
/// if its own `AXFrontmost` agrees; the per-app claim of any other application
/// is never asked, so neither witness decides alone. An active accessory app
/// is never found this way, so its window in front fails closed. WindowServer
/// does not always list the active app's window first (seen across two
/// displays); the regular app it lists first then denies `AXFrontmost` and
/// the answer is nil. `NSWorkspace` is not a witness: a helper without a
/// running run loop sees stale activation state.
func resolveFrontmostApplication<Witnesses: FrontmostApplicationWitnesses>(
  _ witnesses: Witnesses
) -> Int32? {
  switch witnesses.systemWideFocusedApplication() {
  case .application(let pid):
    return pid > 0 ? pid : nil
  case .failed(let error):
    guard systemWideFocusUnanswered.contains(error), witnesses.sessionIsUnlockedOnConsole(),
      let owner = witnesses.windowServerFrontmostOwner(), owner > 0,
      witnesses.reportsItselfFrontmost(owner) else { return nil }
    return owner
  }
}

/// Keyboard focus needs the verified process frontmost and its own focused
/// window to be the target. The window is read only once the process is
/// proven frontmost: an inactive app still reports a focused window.
func keyboardFocusIsProven<Witnesses: FrontmostApplicationWitnesses>(
  _ witnesses: Witnesses, process: Int32, focusedWindowIsTarget: () -> Bool
) -> Bool {
  resolveFrontmostApplication(witnesses) == process && focusedWindowIsTarget()
}
