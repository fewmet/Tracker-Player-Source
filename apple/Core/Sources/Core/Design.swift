import Foundation

// Customize: the same rules and the same saved form as the site's customize.js.

public struct Drawing: Decodable, Sendable {
    public let d: String, fill: Bool, stroke: Double, round: Bool, joined: Bool, even: Bool?, m: [Double]?
    public init(d: String, fill: Bool, stroke: Double = 0, round: Bool = true, joined: Bool = true, even: Bool? = nil, m: [Double]? = nil) { self.d = d; self.fill = fill; self.stroke = stroke; self.round = round; self.joined = joined; self.even = even; self.m = m }
}
public struct Named: Decodable, Sendable { public let id: String, name: String }
public struct Figure: Decodable, Sendable { public let id: String, name: String, shapes: [Drawing] }
public struct Skip: Decodable, Sendable { public let id: String, name: String, back: String, next: String }
public struct Slot: Decodable, Sendable {
    public let id: String, label: String, group: String, tone: String, pair: String, button: Bool, off: Bool, size: Double, shapes: [Drawing]
}

public struct DesignColors: Codable, Equatable, Sendable {
    public var accent: String, bg: String, text: String, panel: String
    public init(accent: String, bg: String, text: String, panel: String) { self.accent = accent; self.bg = bg; self.text = text; self.panel = panel }
}
public struct DesignLook: Codable, Equatable, Sendable {
    public var id = "tracker", name = "Match tracker", colors: DesignColors?, font = "default", icons = "default", shape = "circle", corners = 12.0, pack: String?, skip: String?
    public init() {}
}
/** What an icon is drawn from: one of the styles, a shape, a picture (a data: address), or nothing. */
public struct DesignBase: Codable, Equatable, Sendable {
    public var t: String, v: String?
    public init(_ t: String, _ v: String? = nil) { self.t = t; self.v = v }
}
public struct DesignSlot: Codable, Equatable, Sendable {
    public var base: DesignBase?, ink: String?, color: String?, bg: String?, fill: Bool?, size: Double?
    public init() {}
    public var isEmpty: Bool { self == DesignSlot() }
}
public struct DesignPicture: Codable, Equatable, Sendable {
    public var src: String, dim: Double
    public init(src: String, dim: Double) { self.src = src; self.dim = dim }
}
public struct DesignSet: Codable, Equatable, Sendable {
    public var look = DesignLook(), slots: [String: DesignSlot] = [:], bg: DesignPicture?
    public init(look: DesignLook = DesignLook(), slots: [String: DesignSlot] = [:], bg: DesignPicture? = nil) { self.look = look; self.slots = slots; self.bg = bg }
}
public struct DesignState: Codable, Equatable, Sendable {
    public var v = 1, look = DesignLook(), slots: [String: DesignSlot] = [:], bg: DesignPicture?, mine: [DesignSet] = []
    public init() {}
    public var set: DesignSet {
        get { DesignSet(look: look, slots: slots, bg: bg) }
        set { look = newValue.look; slots = newValue.slots; bg = newValue.bg }
    }
}

public struct Design: Decodable, Sendable {
    public let groups: [Named], slots: [Slot], styles: [Named], fonts: [Named], buttons: [Named], shapes: [Figure], rings: [String: String], bell: String
    public let packs: [String: [String: String]], skips: [Skip], themes: [DesignLook], metal: String
    public static let shared = try! JSONDecoder().decode(Design.self, from: Data(designData.utf8))

    public func slot(_ id: String) -> Slot { slots.first { $0.id == id }! }
    public func shape(_ id: String) -> Figure? { shapes.first { $0.id == id } }

    // ring, disc and tile shrink the icon, so a theme only uses them where there is room to read it
    private static let roomy: Set = ["previous", "next", "shuffle", "loop", "lyrics", "queue", "volume", "muted"], shrinking: Set = ["ring", "disc", "tile"]
    /** What a button is drawn from: the listener's own choice, or the theme's. */
    public func base(_ slot: String, _ conf: DesignSlot?, _ look: DesignLook) -> DesignBase {
        if let own = conf?.base { return own }
        if let pack = look.pack {
            let skip = skips.first { $0.id == look.skip }
            let shape = slot == "previous" ? skip?.back : slot == "next" ? skip?.next : slot == "knob" && look.skip == "tonka" ? "gem" : packs[pack]?[slot]
            if let shape, !shape.isEmpty { return DesignBase("shape", shape) }
        }
        return DesignBase("style", slot == "knob" || (Self.shrinking.contains(look.icons) && !Self.roomy.contains(slot)) ? "default" : look.icons)
    }

    // ---- reading what was saved, dropping whatever is not known or not safe
    public func clean(_ raw: Any?) -> DesignState {
        guard let raw = raw as? JSON, (raw["v"] as? NSNumber)?.doubleValue == 1 else { return DesignState() }
        var state = DesignState()
        state.set = cleanSet(raw)
        state.mine = (raw["mine"] as? [Any] ?? []).map { cleanSet($0 as? JSON ?? [:]) }
        return state
    }
    private func number(_ value: Any?, _ low: Double, _ high: Double, _ other: Double) -> Double { (value as? NSNumber).map { min(high, max(low, $0.doubleValue)) } ?? other }
    private func cleanSet(_ raw: JSON) -> DesignSet {
        var slots: [String: DesignSlot] = [:]
        for slot in self.slots { let one = cleanSlot((raw["slots"] as? JSON)?[slot.id] as? JSON); if !one.isEmpty { slots[slot.id] = one } }
        let bg = raw["bg"] as? JSON
        return DesignSet(look: cleanLook(raw["look"] as? JSON ?? [:]), slots: slots, bg: picture(bg?["src"]).map { DesignPicture(src: $0, dim: number(bg?["dim"], 0, 0.95, 0.6)) })
    }
    private func cleanSlot(_ raw: JSON?) -> DesignSlot {
        var out = DesignSlot()
        guard let raw else { return out }
        if let base = raw["base"] as? JSON, let t = base["t"] as? String {
            let v = base["v"] as? String ?? ""
            if t == "blank" { out.base = DesignBase("blank") } else if t == "img", let src = picture(v) { out.base = DesignBase("img", src) }
            else if t == "shape" && shape(v) != nil || t == "style" && styles.contains(where: { $0.id == v }) { out.base = DesignBase(t, v) }
        }
        out.ink = picture(raw["ink"]); out.color = color(raw["color"]); out.bg = color(raw["bg"])
        if (raw["fill"] as? NSNumber)?.boolValue == true { out.fill = true }
        let size = number(raw["size"], 0.5, 1.8, 1)
        if size != 1 { out.size = size }
        return out
    }
    private func cleanLook(_ raw: JSON) -> DesignLook {
        func known(_ key: String, _ list: [Named], _ other: String) -> String { list.first { $0.id == raw[key] as? String }?.id ?? other }
        var out = DesignLook()
        out.id = String(((raw["id"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "tracker").prefix(60))
        out.name = String(((raw["name"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "Theme").prefix(60))
        if let set = raw["colors"] as? JSON, let accent = color(set["accent"]), let bg = color(set["bg"]), let text = color(set["text"]), let panel = color(set["panel"]) { out.colors = DesignColors(accent: accent, bg: bg, text: text, panel: panel) }
        out.font = known("font", fonts, "default"); out.icons = known("icons", styles, "default"); out.shape = known("shape", buttons, "circle")
        out.corners = number(raw["corners"], 0, 50, 12)
        if let pack = raw["pack"] as? String, packs[pack] != nil { out.pack = pack; out.skip = skips.first { $0.id == raw["skip"] as? String }?.id ?? "tonka" }
        return out
    }
    private func color(_ value: Any?) -> String? { (value as? String).flatMap { $0.range(of: "^#[0-9a-fA-F]{6}$", options: .regularExpression) == nil ? nil : $0 } }
    private func picture(_ value: Any?) -> String? {
        guard let text = value as? String, let comma = text.firstIndex(of: ","), text.hasPrefix("data:image/"), ["png", "jpeg", "webp", "gif"].contains(where: { text[..<comma] == "data:image/\($0);base64" }) else { return nil }
        let rest = text[text.index(after: comma)...].utf8
        return !rest.isEmpty && rest.allSatisfy { (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) || $0 == 43 || $0 == 47 || $0 == 61 } ? text : nil
    }
}

// ---- colours, as #rrggbb
public func rgb(_ hex: String) -> [Double] { let value = Int(hex.dropFirst(), radix: 16) ?? 0; return [Double(value >> 16 & 255), Double(value >> 8 & 255), Double(value & 255)] }
/** Rounds halves up, as the site does. */
public func hex(_ parts: [Double]) -> String { "#" + parts.map { let text = String(Int(($0 + 0.5).rounded(.down)), radix: 16); return text.count < 2 ? "0" + text : text }.joined() }
public func blend(_ from: String, _ to: String, _ amount: Double) -> String { hex(zip(rgb(from), rgb(to)).map { $0 + ($1 - $0) * amount }) }
func brightness(_ hex: String) -> Double {
    let p = rgb(hex).map { $0 / 255 <= 0.03928 ? $0 / 255 / 12.92 : pow(($0 / 255 + 0.055) / 1.055, 2.4) }
    return 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}
func contrast(_ a: String, _ b: String) -> Double { let x = brightness(a), y = brightness(b); return (max(x, y) + 0.05) / (min(x, y) + 0.05) }
public func inkOn(_ hex: String) -> String { contrast(hex, "#0a0a0a") > contrast(hex, "#ffffff") ? "#0a0a0a" : "#ffffff" }
/** The pages are built dark, so colours that would make them unreadable are pulled back. */
public func readable(_ picked: DesignColors) -> DesignColors {
    var safe = picked
    func pull(_ color: inout String, _ to: String, _ amount: Double, while bad: (String) -> Bool) { for _ in 0..<20 { if !bad(color) { return }; color = blend(color, to, amount) } }
    pull(&safe.bg, "#000000", 0.15) { brightness($0) > 0.06 }
    pull(&safe.panel, "#000000", 0.15) { brightness($0) > 0.08 }
    let (bg, panel) = (safe.bg, safe.panel)
    pull(&safe.text, "#ffffff", 0.2) { min(contrast($0, panel), contrast($0, bg)) < 7 }
    pull(&safe.accent, "#ffffff", 0.12) { min(contrast($0, panel), contrast($0, bg)) < 4.5 }
    return safe
}
