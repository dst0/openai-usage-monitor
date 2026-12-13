import CoreGraphics
import Foundation

/// ChatGPT copies exactly this prefix plus the selected local task ID.
private let copiedTaskLinkPrefix = Array("codex://threads/".utf8)

/// Returns the canonical task ID only when the shortcut produced exactly one
/// clipboard write and nothing wrote again while the link was being read.
/// More writes are ambiguous because another app may have raced with
/// ChatGPT's copy action; one competing write of a valid link is still
/// indistinguishable, so callers must not treat the ID as window-attributed.
func validateCopiedTaskLink(
  _ link: String?, beforeChange: Int, afterChange: Int, confirmedChange: Int
) -> String? {
  guard beforeChange < Int.max, afterChange == beforeChange + 1,
    confirmedChange == afterChange, let link else { return nil }
  return taskID(fromLink: link)
}

/// The canonical task ID of exactly `codex://threads/<id>`, or nil.
func taskID(fromLink link: String) -> String? {
  let bytes = Array(link.utf8)
  guard bytes.starts(with: copiedTaskLinkPrefix) else { return nil }
  return canonicalTaskID(String(decoding: bytes.dropFirst(copiedTaskLinkPrefix.count), as: UTF8.self))
}

/// Returns `id` only when it is a lowercase hyphenated UUID, the form
/// ChatGPT puts in a copied task link.
func canonicalTaskID(_ id: String) -> String? {
  let bytes = Array(id.utf8)
  guard bytes.count == 36 else { return nil }
  for (index, byte) in bytes.enumerated() {
    if [8, 13, 18, 23].contains(index) {
      guard byte == 45 else { return nil }
    } else {
      guard (48...57).contains(byte) || (97...102).contains(byte) else { return nil }
    }
  }
  return id
}

/// The task link ChatGPT navigates to, built only from a canonical task ID.
func taskLink(for id: String) -> URL? {
  guard let id = canonicalTaskID(id) else { return nil }
  return URL(string: "codex://threads/\(id)")
}

/// Pairs each WindowServer window ID with exactly one Accessibility standard
/// window by frame and returns the Accessibility index for each ID, in order.
/// Returns nil when an ID has no frame, matches zero or several Accessibility
/// frames, or shares its match with another ID. Equal frames, such as native
/// window tabs, therefore fail closed instead of being paired by guesswork.
func uniqueWindowFrameMapping(
  ids: [UInt32], windowServerFrames: [UInt32: CGRect], accessibilityFrames: [CGRect]
) -> [Int]? {
  guard !ids.isEmpty, Set(ids).count == ids.count,
    windowServerFrames.count == ids.count,
    accessibilityFrames.count == ids.count else { return nil }
  var claimed = Set<Int>()
  var mapping: [Int] = []
  for id in ids {
    guard let frame = windowServerFrames[id] else { return nil }
    let matches = accessibilityFrames.indices.filter { framesMatch(accessibilityFrames[$0], frame) }
    guard matches.count == 1, claimed.insert(matches[0]).inserted else { return nil }
    mapping.append(matches[0])
  }
  return mapping
}

/// Inspected Desktop builds: all bind `copyDeeplink` to CmdOrCtrl+Alt+L,
/// route a task link to the most recently focused primary window, and expose
/// File > New Window when multiwindow is enabled. Another build is refused
/// until its bundle is re-inspected. This proves static routing, not that a
/// cold task will mount after an account change.
/// 26.1209.41427 also passed a live rehearsal on macOS 27.3; its Copy deeplink
/// writes only while the window shows a chat.
let verifiedDesktopBundleIdentifier = "com.openai.codex"
private let inspectedDesktopBuilds = [
  (version: "26.924.22138", build: "11645"),
  (version: "26.928.31416", build: "12553"),
  (version: "26.1120.50957", build: "30866"),
  (version: "26.1209.41427", build: "40556"),
]

func isVerifiedDesktopBuild(bundleIdentifier: String?, version: String?, buildNumber: String?) -> Bool {
  bundleIdentifier == verifiedDesktopBundleIdentifier && inspectedDesktopBuilds.contains {
    $0.version == version && $0.build == buildNumber
  }
}

/// The bundle on disk describes the running code only if it was not
/// replaced after the process launched. Unknown dates fail closed.
func bundleUnchangedSinceLaunch(infoModified: Date?, launched: Date?) -> Bool {
  guard let infoModified, let launched else { return false }
  return infoModified <= launched
}

/// macOS App Shortcuts (`NSUserKeyEquivalents`) can assign Cmd+Opt+L to any
/// menu item. Returns true when the value is malformed or any entry is
/// exactly Cmd+Opt+L, written as `@` (Command) and `~` (Option) before `l`.
func keyEquivalentsConflictWithCopyShortcut(_ value: Any?) -> Bool {
  guard let value else { return false }
  guard let equivalents = value as? [String: Any] else { return true }
  for equivalent in equivalents.values {
    guard let text = equivalent as? String else { return true }
    let modifiers = Set(text.prefix { "@~$^".contains($0) })
    let key = text.drop { "@~$^".contains($0) }
    if modifiers == ["@", "~"] && key == "l" { return true }
  }
  return false
}

/// Password managers and similar apps mark sensitive or short-lived writes.
/// Such contents are never read, even to reject them.
private let privatePasteboardMarkers: Set<String> = [
  "org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType",
  "de.petermaurer.TransientPasteboardType", "com.agilebits.onepassword",
]

func pasteboardTypesAllowTaskRead(_ types: [String]) -> Bool {
  types.contains("public.utf8-plain-text") && !pasteboardTypesArePrivate(types)
}

/// Private contents are neither read nor preserved for restoration.
func pasteboardTypesArePrivate(_ types: [String]) -> Bool {
  !privatePasteboardMarkers.isDisjoint(with: types)
}

/// macOS 15.4 and later may ask the user before a programmatic pasteboard
/// read (behaviors 0 default and 1 ask), allow it silently (2), or deny it
/// (3). An app appears in System Settings, where Always Allow can be chosen,
/// only after it has asked once, so asking is permitted: a prompt that moves
/// focus makes the probe fail closed. Deny and unknown values refuse before
/// any visible change. The behavior is nil on systems without the setting.
func pasteboardReadIsPermitted(accessBehavior: Int?) -> Bool {
  guard let accessBehavior else { return true }
  return (0...2).contains(accessBehavior)
}
