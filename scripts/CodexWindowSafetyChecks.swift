import ApplicationServices
import Cocoa

enum BannerWindowFrameResult {
  case notCandidate
  case invalidGeometry
  case frame(CGRect)
}

/// Classifies a WindowServer record without trusting its bounds object or
/// numbers. A malformed window belonging to the target process blocks banner
/// placement rather than being silently skipped.
func bannerWindowFrame(_ info: [String: Any], expectedPID: pid_t) -> BannerWindowFrameResult {
  guard (info[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == expectedPID,
    (info[kCGWindowLayer as String] as? NSNumber)?.intValue == 0,
    (info[kCGWindowAlpha as String] as? NSNumber)?.doubleValue ?? 0 > 0 else {
    return .notCandidate
  }
  guard let bounds = info[kCGWindowBounds as String] as? [String: Any],
    let x = finiteWindowNumber(bounds["X"]),
    let y = finiteWindowNumber(bounds["Y"]),
    let width = finiteWindowNumber(bounds["Width"]),
    let height = finiteWindowNumber(bounds["Height"]),
    width > 0, height > 0 else { return .invalidGeometry }
  let frame = CGRect(x: x, y: y, width: width, height: height)
  guard frame.maxX.isFinite, frame.maxY.isFinite,
    (frame.width * frame.height).isFinite else { return .invalidGeometry }
  guard width >= 300, height >= 250 else { return .notCandidate }
  return .frame(frame)
}

/// An unnamed offscreen renderer can be excluded only when it does not share
/// the frame of any Accessibility standard window. A title that is missing,
/// malformed, or unexpected leaves the window's role unproved.
func unidentifiedWindowIsAmbiguous(
  _ info: [String: Any], frame: CGRect, standardFrames: [CGRect]
) -> Bool {
  guard let name = info[kCGWindowName as String] as? String, name.isEmpty else { return true }
  if (info[kCGWindowIsOnscreen as String] as? NSNumber)?.boolValue == true { return true }
  return standardFrames.contains { framesMatch($0, frame) }
}

/// A WindowServer record is a ChatGPT standard window when WindowServer names
/// it "ChatGPT", or when its name is the exact, non-empty title of an
/// Accessibility standard window with the same frame. ChatGPT 26.1209 titles
/// a window with the chat it shows, so a window with a chat open is no longer
/// named "ChatGPT". Any other name leaves the record unidentified.
func windowServerRecordIsStandardWindow(
  name: String, frame: CGRect, standardWindows: [(frame: CGRect, title: String?)]
) -> Bool {
  if name == "ChatGPT" { return true }
  guard !name.isEmpty else { return false }
  return standardWindows.contains { $0.title == name && framesMatch($0.frame, frame) }
}

func framesMatch(_ left: CGRect, _ right: CGRect) -> Bool {
  abs(left.minX - right.minX) <= 2 && abs(left.minY - right.minY) <= 2 &&
    abs(left.width - right.width) <= 2 && abs(left.height - right.height) <= 2
}

private func finiteWindowNumber(_ value: Any?) -> CGFloat? {
  guard let number = value as? NSNumber,
    CFGetTypeID(number) != CFBooleanGetTypeID() else { return nil }
  let value = CGFloat(number.doubleValue)
  return value.isFinite ? value : nil
}

func processIdentityMatches(
  _ pid: pid_t, expectedBirth: String, birthReader: (pid_t) -> String?
) -> Bool {
  !expectedBirth.isEmpty && birthReader(pid) == expectedBirth
}
