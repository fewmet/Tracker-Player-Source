import Core
import SwiftUI

struct Palette: Equatable {
    let bg, sheet, accent, bright, text, ink, raised: Color
    /** The bars along the bottom, and the windows over the page and the small player. */
    let chrome, dialog: Color
    /** Whether the listener's own colours are on. */
    var own = false
    var muted: Color { text.opacity(own ? 0.66 : 0.58) }
    var line: Color { own ? text.opacity(0.11) : .white.opacity(0.1) }
    var soft: Color { accent.opacity(own ? 0.17 : 0.16) }

    init(_ picked: DesignColors) {
        let c = readable(picked)
        bg = Color(hex: c.bg); sheet = Color(hex: c.panel); accent = Color(hex: c.accent); bright = Color(hex: blend(c.accent, "#ffffff", 0.35)); text = Color(hex: c.text); ink = Color(hex: inkOn(c.accent)); raised = Color(hex: blend(c.panel, c.text, 0.08))
        chrome = Color(hex: blend(c.bg, c.panel, 0.6)); dialog = Color(hex: blend(c.panel, c.text, 0.12)); own = true
    }

    init(_ c: [UInt32]) {
        let colors = c.map { Color(red: Double($0 >> 16 & 255) / 255, green: Double($0 >> 8 & 255) / 255, blue: Double($0 & 255) / 255) }
        bg = colors[0]; sheet = colors[1]; accent = colors[2]; bright = colors[3]; text = colors[4]; ink = colors[5]; raised = colors[6]; chrome = colors[7]; dialog = colors[8]
    }
    // the site's own colours for each artist
    private static let known: [String: Palette] = [
        "green": Palette([0x050906, 0x101610, 0x4CE364, 0x6BFF7C, 0xF4FFF6, 0x04140A, 0x1A211B, 0x0A100B, 0x262D27]),
        "mono": Palette([0x080808, 0x121212, 0xC9C9C9, 0xFFFFFF, 0xF2F2F2, 0x0A0A0A, 0x1A1A1A, 0x0B0B0B, 0x222222]),
        "violet": Palette([0x0A0710, 0x141021, 0xC08CFF, 0xE0C4FF, 0xF6F0FF, 0x12061F, 0x1E162C, 0x0E0A16, 0x2C223C]),
        "crimson": Palette([0x0C0505, 0x160A0A, 0xFF5A5F, 0xFF8A8E, 0xFFF2F2, 0x1A0304, 0x221010, 0x100808, 0x301A1A]),
        "amber": Palette([0x0D0A04, 0x171208, 0xFFB32E, 0xFFCD6B, 0xFFF8EC, 0x1C1200, 0x241C0E, 0x120E06, 0x322816]),
        "ice": Palette([0x04090D, 0x0C151B, 0x5CC8FF, 0x9ADCFF, 0xEEF8FF, 0x03151F, 0x16222C, 0x0A1218, 0x20303C]),
        "sand": Palette([0x0B0906, 0x161310, 0xD9C39A, 0xF0E2C4, 0xF8F3EA, 0x171208, 0x28231C, 0x14110D, 0x363028]),
        "indigo": Palette([0x06070F, 0x101324, 0x8E9BFF, 0xBCC4FF, 0xEEF0FF, 0x080B1C, 0x1C2036, 0x0E101E, 0x282C44]),
        "aqua": Palette([0x030B0B, 0x0B1717, 0x4FE0D0, 0x8EF0E5, 0xEEFFFC, 0x02201C, 0x142624, 0x081414, 0x1E3432]),
        "magenta": Palette([0x0C0610, 0x180C1E, 0xF45CE0, 0xFF9BEE, 0xFDEFFF, 0x2C0526, 0x2A1432, 0x150B1B, 0x3A1C44]),
        "copper": Palette([0x0D0705, 0x1A100B, 0xFF8A3D, 0xFFB07A, 0xFFF3EA, 0x2A1004, 0x2C180E, 0x160D09, 0x3C2214]),
        "rose": Palette([0x0D0509, 0x1A0D13, 0xFF6F9C, 0xFFA3BF, 0xFFF0F4, 0x2A0713, 0x2A141E, 0x160A10, 0x3A1C28]),
    ]
    static let green = known["green"]!

    /** The listener's theme, or else the colours of the tracker. */
    @MainActor static func now() -> Palette { design.state.look.colors.map(Palette.init) ?? of(model.artist) }
    static func of(_ artist: Artist?) -> Palette {
        let hex = artist?.accent.replacingOccurrences(of: "#", with: "") ?? ""
        guard hex.count == 6, let value = UInt32(hex, radix: 16) else { return known[artist?.theme ?? ""] ?? green }
        let r = Double(value >> 16 & 255) / 255, g = Double(value >> 8 & 255) / 255, b = Double(value & 255) / 255
        let top = max(r, g, b), low = min(r, g, b), gap = top - low, light = (top + low) / 2
        let hue = gap == 0 ? 0 : top == r ? ((g - b) / gap + 6).truncatingRemainder(dividingBy: 6) / 6 : top == g ? ((b - r) / gap + 2) / 6 : ((r - g) / gap + 4) / 6
        let sat = min(max(gap == 0 ? 0 : gap / (1 - abs(2 * light - 1)), 0.35), 0.9)
        func tone(_ s: Double, _ l: Double) -> UInt32 {
            func part(_ n: Double) -> UInt32 { let k = (n + hue * 12).truncatingRemainder(dividingBy: 12); return UInt32(((l - s * min(l, 1 - l) * max(-1, min(k - 3, 9 - k, 1))) * 255).rounded()) }
            return part(0) << 16 | part(8) << 8 | part(4)
        }
        func tint(_ part: Double, _ g: UInt32, _ b: UInt32) -> UInt32 { UInt32((hue * 360 / part).rounded()) << 16 | g << 8 | b }
        return Palette([tone(min(sat, 0.45), 0.045), tone(min(sat, 0.40), 0.09), value, tone(sat, 0.78), tone(0.6, 0.97), tone(sat, 0.09), tint(10, 22, 40), tint(16, 11, 20), tint(8, 30, 54)])
    }
}
private struct LookKey: EnvironmentKey { static let defaultValue = Palette.green }
extension EnvironmentValues { var look: Palette { get { self[LookKey.self] } set { self[LookKey.self] = newValue } } }

extension Font {
    static let page = Font.system(size: 28, weight: .bold), head = Font.system(size: 20, weight: .bold)
    static let row = Font.system(size: 16, weight: .medium), text = Font.system(size: 16), small = Font.system(size: 14)
}

/** Gets a little darker while a finger is on it. */
struct Press: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { configuration.label.contentShape(.rect).opacity(configuration.isPressed ? 0.6 : 1) }
}

struct IconBtn: View {
    let icon: String, label: String
    var tint: Color?
    var size: CGFloat = 20
    let run: () -> Void
    @Environment(\.look) private var look
    var body: some View {
        Button(action: run) { Image(systemName: icon).font(.system(size: size, weight: .semibold)).foregroundStyle(tint ?? look.text).frame(width: 46, height: 46) }
            .buttonStyle(Press()).accessibilityLabel(label).help(label)
    }
}

struct MainButton: View {
    let text: String
    var icon: String?
    var quiet = false
    let run: () -> Void
    @Environment(\.look) private var look
    @Environment(\.isEnabled) private var on
    var body: some View {
        Button(action: run) {
            HStack(spacing: 8) { if let icon { Image(systemName: icon) }; Text(text).lineLimit(1) }
                .font(.system(size: 16, weight: .bold)).foregroundStyle(quiet ? look.text : look.ink).padding(.horizontal, 16).frame(maxWidth: .infinity, minHeight: 46)
                .background(quiet ? .white.opacity(0.1) : look.accent, in: .rect(cornerRadius: 12)).opacity(on ? 1 : 0.45)
        }.buttonStyle(Press())
    }
}

private let tags: [String: UInt32] = ["snippet": 0xFF6B6B, "partial": 0xF2C14E, "beat only": 0xB9A8F2, "tagged": 0x8FD46F, "full": 0x5FCBE0, "og file": 0x4FE39A, "confirmed": 0xD4D4D4, "rumored": 0xA8A8A8, "conflicting sources": 0x8A8A8A]
func tagColor(_ text: String) -> Color? { tags[text.lowercased()].map { Color(red: Double($0 >> 16 & 255) / 255, green: Double($0 >> 8 & 255) / 255, blue: Double($0 & 255) / 255) } }

struct EmptyNote: View {
    let text: String
    var action: String?
    var run: () -> Void = {}
    @Environment(\.look) private var look
    @Environment(\.desk) private var desk
    @Environment(\.side) private var side
    var body: some View {
        VStack(alignment: desk ? .leading : .center, spacing: 16) {
            Text(text).font(.system(size: 14, weight: .semibold)).foregroundStyle(look.dim).multilineTextAlignment(desk ? .leading : .center)
            if let action { MainButton(text: action, quiet: true, run: run).fixedSize() }
        }.frame(maxWidth: .infinity, alignment: desk ? .leading : .center).padding(.horizontal, desk ? side : 24).padding(.vertical, desk ? 26 : 40)
    }
}
func count(_ n: Int, _ one: String) -> String { "\(n.formatted()) \(n == 1 ? one : one + "s")" }
