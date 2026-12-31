import Foundation

// Spaces as a browser counts them.
let S = "[\\s\\u00a0\\ufeff\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000]"
private let blanks = CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "\u{feff}"))

public typealias JSON = [String: Any]
public func parseJSON(_ text: String?) -> Any? { text.flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8), options: .fragmentsAllowed) } }
public func jsonText(_ value: Any) -> String {
    (try? JSONSerialization.data(withJSONObject: value, options: [.withoutEscapingSlashes, .fragmentsAllowed])).map { String(decoding: $0, as: UTF8.self) } ?? "null"
}
public extension Dictionary where Key == String, Value == Any {
    func text(_ key: String) -> String { (self[key] as? String) ?? (self[key] as? NSNumber)?.stringValue ?? "" }
}

extension String {
    var trimmed: String { trimmingCharacters(in: blanks) }
    var lines: [String] { replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n") }
    var units: Int { utf16.count }
}

struct Pattern: @unchecked Sendable {
    let regex: NSRegularExpression
    init(_ text: String, ignoreCase: Bool = false) { regex = try! NSRegularExpression(pattern: text, options: ignoreCase ? .caseInsensitive : []) }
    private func all(_ text: String) -> NSRange { NSRange(location: 0, length: text.utf16.count) }
    func matches(_ text: String) -> Bool { regex.firstMatch(in: text, range: all(text)) != nil }
    func replace(_ text: String, _ with: String) -> String { regex.stringByReplacingMatches(in: text, range: all(text), withTemplate: with) }
    func ranges(_ text: String) -> [NSRange] { regex.matches(in: text, range: all(text)).map(\.range) }
    /** The groups of the first match, "" for one that took no part. */
    func groups(_ text: String) -> [String]? { regex.firstMatch(in: text, range: all(text)).map { groups($0, text) } }
    func allGroups(_ text: String) -> [[String]] { regex.matches(in: text, range: all(text)).map { groups($0, text) } }
    private func groups(_ found: NSTextCheckingResult, _ text: String) -> [String] {
        (0..<found.numberOfRanges).map { found.range(at: $0).location == NSNotFound ? "" : (text as NSString).substring(with: found.range(at: $0)) }
    }
}
let SPACES = Pattern("\(S)+")

/** "2:03" in seconds, 0 when it is not a length. */
/** When a song counts as heard, in seconds: half of it, but never before 20 seconds nor after 4 minutes. */
public func scrobbleAt(_ length: Double) -> Double { length > 0 ? min(max(length / 2, 20), 240) : 20 }

public func trackSeconds(_ text: String) -> Int {
    var clean = text
    if let plus = clean.firstIndex(of: "+") { clean.remove(at: plus) }
    let parts = clean.trimmed.components(separatedBy: ":").map { part -> Int? in let t = part.trimmed; return t.isEmpty ? 0 : Int(t) }
    guard (2...3).contains(parts.count), !parts.contains(nil) else { return 0 }
    return parts.reduce(0) { $0 * 60 + $1! }
}

public func clock(_ seconds: Double) -> String {
    guard seconds.isFinite, seconds >= 0 else { return "0:00" }
    return "\(Int(seconds) / 60):" + String(format: "%02d", Int(seconds) % 60)
}
