import Foundation

/** What someone made of a song: the parts that stay, in the order they play, in seconds of the file. The site's editor.js counts the same way. */
public struct SongEdit: Equatable, Sendable {
    public struct Part: Equatable, Sendable { public let a, b: Double
        /** The silence before the part, in seconds. Below zero it starts while the one before it still plays. */
        public let gap: Double
        public init(a: Double, b: Double, gap: Double = 0) { self.a = a; self.b = b; self.gap = gap } }
    public let parts: [Part], length: Double
    /** The text the editor gave, for opening it again. */
    public let text: String
    /** Everything that decides how it sounds: a, b, fade in, fade out, gap and track of every part. */
    private let numbers: [Double]
    public func sounds(like other: SongEdit) -> Bool { numbers.count == other.numbers.count && zip(numbers, other.numbers).allSatisfy { abs($0 - $1) < 1e-6 } }
    public init?(_ text: String) {
        guard let raw = parseJSON(text) as? JSON, let list = raw["parts"] as? [JSON], !list.isEmpty else { return nil }
        parts = list.compactMap { part in (part["a"] as? NSNumber).flatMap { a in (part["b"] as? NSNumber).map { Part(a: a.doubleValue, b: $0.doubleValue, gap: (part["gap"] as? NSNumber)?.doubleValue ?? 0) } } }
        guard parts.count == list.count, parts.allSatisfy({ $0.b > $0.a }) else { return nil }
        length = (raw["length"] as? NSNumber)?.doubleValue ?? 0
        numbers = list.flatMap { part in ["a", "b", "in", "out", "gap", "track"].map { (part[$0] as? NSNumber)?.doubleValue ?? 0 } }
        self.text = text
    }
    /** How long the edited song plays: where the last part ends, on either track. */
    public var plays: Double {
        var at = 0.0, end = 0.0
        for part in parts { at += part.gap + part.b - part.a; end = max(end, at) }
        return end
    }
    /** Where a moment of the edited song is in the file. */
    public func toFile(_ at: Double) -> Double {
        var at = at
        for part in parts {
            at -= part.gap
            if at < part.b - part.a { return part.a + max(at, 0) }
            at -= part.b - part.a
        }
        return parts.last!.b
    }
    /** Where a moment of the file is in the edited song. A moment that was cut is where the song goes on after it. */
    public func fromFile(_ at: Double) -> Double {
        var before = 0.0, next: Double?
        for part in parts {
            before += part.gap
            if at >= part.a && at < part.b { return before + at - part.a }
            if next == nil && at < part.a { next = before }
            before += part.b - part.a
        }
        return next ?? before
    }
}
