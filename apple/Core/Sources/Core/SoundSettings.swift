import Foundation

/** How the listener wants songs to sound. The site and Android keep the same text. */
public struct SoundSettings: Equatable, Sendable {
    public struct Preset: Equatable, Sendable, Identifiable {
        public let name: String, bars: [Double]
        public var id: String { name }
        public init(name: String, bars: [Double]) { self.name = name; self.bars = bars }
    }
    public static let hertz = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"]
    public static let presets: [Preset] = [
        Preset(name: "Flat", bars: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        Preset(name: "Bass boost", bars: [6, 5.5, 4, 2, 0, 0, 0, 0, 0, 0]),
        Preset(name: "Deep 808s", bars: [8, 6, 2, -1, -2, -1, 0, 0, 1, 1]),
        Preset(name: "Less bass", bars: [-7, -5.5, -3.5, -1.5, 0, 0, 0, 0, 0, 0]),
        Preset(name: "Vocals", bars: [-3, -2.5, -1, 0, 1.5, 3, 3.5, 2.5, 1, 0]),
        Preset(name: "Bright", bars: [0, 0, 0, 0, 0, 0.5, 1.5, 3, 4.5, 5.5]),
        Preset(name: "Soft highs", bars: [0, 0, 0, 0, 0, 0, -1, -2.5, -4, -5.5]),
        Preset(name: "Hip-hop", bars: [5, 4.5, 2, 0.5, -1, -0.5, 1, 1.5, 2, 2.5]),
        Preset(name: "Rock", bars: [4, 3, 1.5, 0, -1, -0.5, 1, 2.5, 3, 3]),
        Preset(name: "Quiet listening", bars: [6, 4.5, 2, 0, -1, -0.5, 0.5, 2, 4, 4.5]),
        Preset(name: "Small speakers", bars: [-8, -4, 3, 3.5, 1.5, 0, 1, 2, 2, 1]),
    ]
    /** LabBand's styles, in the order of the engine. The last one follows an example. */
    public static let styles: [(name: String, note: String)] = [
        ("Universal", "Full and clear, right for almost any song"), ("Fire", "Heavy bass, loud and aggressive"), ("Clarity", "Lighter lows, so voices and details stand out"),
        ("Tape", "Warm middle and a little grit, like old tape"), ("Natural", "Close to the file, only evened out"), ("Spatial", "Wide, with more space left and right"),
        ("Cinematic", "Smooth and roomy, the least pushed"), ("Punch", "Hard drums, bright and wide"), ("Like a song", "Follows the sound of a song you picked"),
    ]
    public static let example = 8

    public var eq = false, bars = [Double](repeating: 0, count: 10), preset = "Flat", own: [Preset] = []
    public var master = false, style = 0, level = 0.5, low = 0.5, mid = 0.5, high = 0.5, even = true
    /** What was measured of the example, and its name. */
    public var other: [Double] = [], otherName = ""

    public init() {}
    public init(_ text: String?) {
        guard let raw = parseJSON(text) as? JSON else { return }
        func on(_ key: String, _ or: Bool) -> Bool { raw[key] as? Bool ?? or }
        func number(_ key: String, _ or: Double) -> Double { (raw[key] as? NSNumber).map { min(max($0.doubleValue, 0), 1) } ?? or }
        func row(_ value: Any?, _ size: Int) -> [Double]? { (value as? [NSNumber]).flatMap { $0.count == size ? $0.map(\.doubleValue) : nil } }
        eq = on("eq", eq); master = on("master", master); even = on("even", even)
        bars = row(raw["bars"], 10)?.map { min(max($0, -12), 12) } ?? bars
        if !raw.text("preset").isEmpty || raw["preset"] is String { preset = raw.text("preset") }
        own = (raw["own"] as? [JSON] ?? []).compactMap { one in row(one["bars"], 10).map { Preset(name: one.text("name"), bars: $0.map { min(max($0, -12), 12) }) } }
        other = row(raw["other"], 8) ?? []; otherName = raw.text("otherName")
        style = min(max((raw["style"] as? NSNumber)?.intValue ?? 0, 0), Self.example)
        if style == Self.example, other.isEmpty { style = 0 }
        level = number("level", level); low = number("low", low); mid = number("mid", mid); high = number("high", high)
    }
    public var text: String {
        jsonText(["eq": eq, "bars": bars, "preset": preset, "own": own.map { ["name": $0.name, "bars": $0.bars] as JSON }, "master": master, "style": style, "level": level,
                  "low": low, "mid": mid, "high": high, "even": even, "other": other, "otherName": otherName] as JSON)
    }
    /** In the order of master.h. */
    public var numbers: [Float] {
        let first: [Double] = [eq ? 1 : 0] + bars, second: [Double] = [master ? 1 : 0, Double(style), level, low, mid, high, even ? 1 : 0]
        return (first + second + (other.isEmpty ? [Double](repeating: 0, count: 8) : other)).map(Float.init)
    }
    public mutating func use(_ one: Preset) { bars = one.bars; preset = one.name; eq = true }
    public mutating func pull(_ bar: Int, _ to: Double) { bars[bar] = (min(max(to, -12), 12) * 2).rounded() / 2; preset = ""; eq = true }
    /** Whether an earlier play is worth trusting: a beginning alone says too little about a song. */
    public static func enough(_ heard: Double, of seconds: Double) -> Bool { heard >= 90 || (seconds > 0 && heard >= seconds * 0.6 && heard >= 5) }
}

/** What a file is, by how it begins. Nil when it is no sound, such as an error page. */
public func audioKind(_ start: [UInt8]) -> String? {
    func has(_ text: String, _ at: Int = 0) -> Bool { start.count >= at + text.utf8.count && Array(start[at..<(at + text.utf8.count)]) == Array(text.utf8) }
    if has("OggS") { return "ogg" }
    if has("RIFF") { return "wav" }
    if has("fLaC") { return "flac" }
    if has("ftyp", 4) { return "m4a" }
    if has("FORM") { return "aiff" }
    if start.starts(with: [0x1A, 0x45, 0xDF, 0xA3]) { return "webm" }
    if has("ID3") || start.count > 1 && start[0] == 0xFF && start[1] & 0xE0 == 0xE0 { return start.count > 1 && start[0] == 0xFF && start[1] & 0xF6 == 0xF0 ? "aac" : "mp3" }
    return nil
}
