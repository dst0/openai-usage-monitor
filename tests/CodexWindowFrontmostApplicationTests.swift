import ApplicationServices

/// Scripted witnesses: what the system-wide query answers, whether the
/// session is unlocked on the console, which process owns WindowServer's front
/// normal-layer window, and which processes report themselves frontmost. Every read is logged so a test can prove which
/// witnesses a decision consulted.
final class FakeFocusWitnesses: FrontmostApplicationWitnesses {
  var systemWide: SystemWideFocusAnswer
  var frontOwner: Int32?
  var selfReportedFrontmost: Set<Int32>
  var unlockedOnConsole: Bool
  var log: [String] = []

  init(
    _ systemWide: SystemWideFocusAnswer, frontOwner: Int32? = nil, frontmost: Set<Int32> = [],
    unlockedOnConsole: Bool = true
  ) {
    self.systemWide = systemWide
    self.frontOwner = frontOwner
    selfReportedFrontmost = frontmost
    self.unlockedOnConsole = unlockedOnConsole
  }

  func sessionIsUnlockedOnConsole() -> Bool {
    log.append("session")
    return unlockedOnConsole
  }

  func systemWideFocusedApplication() -> SystemWideFocusAnswer {
    log.append("system-wide")
    return systemWide
  }

  func windowServerFrontmostOwner() -> Int32? {
    log.append("window-server")
    return frontOwner
  }

  func reportsItselfFrontmost(_ application: Int32) -> Bool {
    log.append("frontmost \(application)")
    return selfReportedFrontmost.contains(application)
  }
}

@main
struct CodexWindowFrontmostApplicationTests {
  static let desktop: Int32 = 4242
  static let other: Int32 = 777
  /// The answers macOS 27.3 gives for every frontmost app: `cannotComplete`
  /// without a messaging timeout, `noValue` with the helper's 1 s timeout.
  static let unanswered: [AXError] = [.cannotComplete, .noValue]
  /// Every other AXError. None of them may fall back.
  static let refused: [AXError] = [
    .failure, .illegalArgument, .invalidUIElement, .invalidUIElementObserver,
    .attributeUnsupported, .actionUnsupported, .notificationUnsupported, .notImplemented,
    .notificationAlreadyRegistered, .notificationNotRegistered, .apiDisabled,
    .parameterizedAttributeUnsupported, .notEnoughPrecision,
  ]

  static func main() {
    systemWideAnswerIsUsedWithoutOtherWitnesses()
    aSystemWideAnswerThatIsNoProcessIsRefused()
    aLockedOrBackgroundSessionNeverFallsBack()
    eachUnansweredCodeFallsBackToTheAppThatOwnsTheFrontWindowAndSaysSo()
    fallbackFailsClosedWhenTheWitnessesDisagree()
    everyOtherErrorFailsClosedWithoutFallback()
    keyboardFocusNeedsTheDesktopFrontmostAndTheTargetWindowFocused()
    print("Frontmost application witness tests passed")
  }

  static func systemWideAnswerIsUsedWithoutOtherWitnesses() {
    for pid in [desktop, other] {
      // A disagreeing per-app or WindowServer witness never overrides an answer.
      let witnesses = FakeFocusWitnesses(.application(pid), frontOwner: 1, frontmost: [1])
      precondition(resolveFrontmostApplication(witnesses) == pid)
      precondition(witnesses.log == ["system-wide"])
    }
  }

  static func aSystemWideAnswerThatIsNoProcessIsRefused() {
    for pid: Int32 in [0, -1] {
      let witnesses = FakeFocusWitnesses(.application(pid), frontOwner: desktop, frontmost: [desktop])
      precondition(resolveFrontmostApplication(witnesses) == nil)
      precondition(witnesses.log == ["system-wide"])
    }
  }

  /// `noValue` also means no app has focus, as behind the lock screen or
  /// after a fast user switch, where ChatGPT may still own the front window.
  static func aLockedOrBackgroundSessionNeverFallsBack() {
    for code in unanswered {
      let locked = FakeFocusWitnesses(
        .failed(code), frontOwner: desktop, frontmost: [desktop], unlockedOnConsole: false)
      precondition(resolveFrontmostApplication(locked) == nil)
      precondition(locked.log == ["system-wide", "session"])
      precondition(!keyboardFocusIsProven(locked, process: desktop) { true })
    }
  }

  static func eachUnansweredCodeFallsBackToTheAppThatOwnsTheFrontWindowAndSaysSo() {
    for code in unanswered {
      for pid in [desktop, other] {
        let witnesses = FakeFocusWitnesses(.failed(code), frontOwner: pid, frontmost: [pid])
        precondition(resolveFrontmostApplication(witnesses) == pid, "\(code.rawValue)")
        // The per-app claim is asked of WindowServer's front owner only.
        precondition(witnesses.log == ["system-wide", "session", "window-server", "frontmost \(pid)"])
      }
    }
  }

  static func fallbackFailsClosedWhenTheWitnessesDisagree() {
    for code in unanswered {
      // The app that owns the front window does not report itself frontmost.
      let notActive = FakeFocusWitnesses(.failed(code), frontOwner: desktop, frontmost: [])
      precondition(resolveFrontmostApplication(notActive) == nil)
      // Another app claims frontmost, but WindowServer's front window is the Desktop's:
      // the claim of an app that does not own the front window is never asked.
      let claimOnly = FakeFocusWitnesses(.failed(code), frontOwner: desktop, frontmost: [other])
      precondition(resolveFrontmostApplication(claimOnly) == nil)
      precondition(claimOnly.log == ["system-wide", "session", "window-server", "frontmost \(desktop)"])
      // No readable front window: no per-app claim decides alone.
      let noWindow = FakeFocusWitnesses(.failed(code), frontOwner: nil, frontmost: [desktop])
      precondition(resolveFrontmostApplication(noWindow) == nil)
      precondition(noWindow.log == ["system-wide", "session", "window-server"])
      // A non-positive owner is not a process.
      for owner: Int32 in [0, -1] {
        let invalid = FakeFocusWitnesses(.failed(code), frontOwner: owner, frontmost: [owner])
        precondition(resolveFrontmostApplication(invalid) == nil)
        precondition(invalid.log == ["system-wide", "session", "window-server"])
      }
    }
  }

  static func everyOtherErrorFailsClosedWithoutFallback() {
    for code in refused {
      let witnesses = FakeFocusWitnesses(.failed(code), frontOwner: desktop, frontmost: [desktop])
      precondition(resolveFrontmostApplication(witnesses) == nil, "\(code.rawValue)")
      precondition(witnesses.log == ["system-wide"], "\(code.rawValue)")
    }
    // The live reader never reports `.success` as a failure (an answer that
    // is not an application element becomes `.failure`); the resolver still
    // must not treat it as an unanswered query.
    let malformed = FakeFocusWitnesses(.failed(.success), frontOwner: desktop, frontmost: [desktop])
    precondition(resolveFrontmostApplication(malformed) == nil)
  }

  static func keyboardFocusNeedsTheDesktopFrontmostAndTheTargetWindowFocused() {
    let answers: [SystemWideFocusAnswer] = [.application(desktop)] + unanswered.map { .failed($0) }
    for answer in answers {
      let proven = FakeFocusWitnesses(answer, frontOwner: desktop, frontmost: [desktop])
      precondition(keyboardFocusIsProven(proven, process: desktop) { true })
      let wrongWindow = FakeFocusWitnesses(answer, frontOwner: desktop, frontmost: [desktop])
      precondition(!keyboardFocusIsProven(wrongWindow, process: desktop) { false })
    }
    // Another app is frontmost: the Desktop's own focused window does not count,
    // and it is not even read.
    for answer in [SystemWideFocusAnswer.application(other)] + unanswered.map({ .failed($0) }) {
      let elsewhere = FakeFocusWitnesses(answer, frontOwner: other, frontmost: [other, desktop])
      var windowRead = false
      precondition(!keyboardFocusIsProven(elsewhere, process: desktop) { windowRead = true; return true })
      precondition(!windowRead)
    }
    // An unreadable frontmost application never proves focus.
    for code in refused {
      let unreadable = FakeFocusWitnesses(.failed(code), frontOwner: desktop, frontmost: [desktop])
      precondition(!keyboardFocusIsProven(unreadable, process: desktop) { true })
    }
  }
}
