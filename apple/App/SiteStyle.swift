import Core
import SwiftUI

// The site's own shapes and sizes (site-look/look.txt), so that the app and the page look the same.

extension Palette {
    /** The site's --muted, --dim, --hair, --surface and --surface-hi. */
    var soft58: Color { muted }
    var dim: Color { text.opacity(own ? 0.5 : 0.36) }
    var hair: Color { line }
    var surface: Color { own ? text.opacity(0.07) : .white.opacity(0.07) }
    var surfaceHigh: Color { own ? text.opacity(0.13) : .white.opacity(0.12) }
}

/** A round button of the site. It is drawn as small as there, and can be hit in 44 points. */
struct RoundBtn: View {
    let icon: String, label: String
    var size: CGFloat = 34, drawing: CGFloat = 17
    var tint: Color?, ground: Color?
    let run: () -> Void
    @Environment(\.look) private var look
    var body: some View {
        Button(action: run) {
            Icon(icon, drawing).foregroundStyle(tint ?? look.text).frame(width: size, height: size).grounded(icon == "more" || icon == "settings" || icon == "close" ? icon : nil, ground ?? .clear, in: .circle).padding(max(0, (44 - size) / 2)).contentShape(.rect)
        }.buttonStyle(Press()).padding(-max(0, (44 - size) / 2)).accessibilityLabel(label).help(label)
    }
}

/** "Play all" and "Shuffle all". */
struct Pill: View {
    let text: String, icon: String
    var strong = false
    let run: () -> Void
    @Environment(\.look) private var look
    var body: some View {
        Button(action: run) {
            let pack = design.state.look.pack != nil
            HStack(spacing: 7) { if !icon.isEmpty { Icon(icon, pack ? 26 : 15, slot: strong ? "playAll" : "shuffleAll") }; Text(text).font(.system(size: 14, weight: .semibold)).tracking(-0.2) }
                .foregroundStyle(strong ? look.ink : look.accent).padding(.horizontal, 16).frame(height: 38).background { if strong, pack, let metal = Drawings.metal { metal.resizable().scaledToFill() } else { strong ? look.accent : look.soft } }.clipShape(.capsule)
        }.buttonStyle(Press())
    }
}

/** A choice in a row of choices: the sections of a tracker, the filters of the search. */
struct Chip: View {
    let text: String, on: Bool, run: () -> Void
    @Environment(\.look) private var look
    var body: some View {
        Button(action: run) {
            Text(text).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(on ? look.ink : look.soft58).padding(.horizontal, 13).frame(height: 33)
                .background(on ? look.accent : look.surface, in: .capsule).overlay { Capsule().strokeBorder(on ? look.accent : look.hair, lineWidth: 1) }.padding(.vertical, 5).contentShape(.rect)
        }.buttonStyle(Press()).padding(.vertical, -5).accessibilityAddTraits(on ? .isSelected : [])
    }
}

/** The top of every sheet: a way back, the title, the round cross, and a line in small capitals. */
struct SheetTop<End: View>: View {
    let title: String
    var sub = "", back: (String, () -> Void)?
    let close: () -> Void
    @ViewBuilder var end: () -> End
    @Environment(\.look) private var look
    @Environment(\.desk) private var desk
    @Environment(\.side) private var side
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let back, !(desk && back.0 == "Library") {
                Button(action: back.1) { HStack(spacing: 4) { Icon("back", 15); Text(back.0).font(.system(size: 15, weight: .semibold)) }.foregroundStyle(look.accent).frame(height: 30).contentShape(.rect) }.buttonStyle(Press()).accessibilityLabel("Back to \(back.0)")
            }
            HStack(spacing: 10) {
                Text(title).font(.system(size: desk ? 30 : 22, weight: .bold)).tracking(desk ? -0.8 : -0.5).lineLimit(2).frame(maxWidth: .infinity, alignment: .leading).accessibilityAddTraits(.isHeader)
                end()
                if !desk { RoundBtn(icon: "close", label: "Close", size: 32, drawing: 15, tint: look.soft58, ground: look.surfaceHigh, run: close).keyboardShortcut(.cancelAction) }
            }.frame(minHeight: desk ? 40 : 32)
            if !sub.isEmpty { Capitals(sub).padding(.top, desk ? 0 : 5) }
        }.padding(.horizontal, side).padding(.top, desk ? 28 : 0).padding(.bottom, desk ? (sub.isEmpty ? 6 : 11) : 12)
    }
}
extension SheetTop where End == EmptyView {
    init(title: String, sub: String = "", back: (String, () -> Void)? = nil, close: @escaping () -> Void) { self.init(title: title, sub: sub, back: back, close: close) { EmptyView() } }
}

/** The line over a list of things to tick. */
struct PickBar: View {
    let picked: Int, of: Int
    let all: () -> Void, clear: () -> Void
    var cancel: (() -> Void)?
    @Environment(\.look) private var look
    var body: some View {
        HStack(spacing: 14) {
            LinkBtn(text: "Select all", run: all)
            LinkBtn(text: "Clear", run: clear)
            if let cancel { LinkBtn(text: "Cancel", run: cancel) }
            Text(picked == 0 ? "none selected" : "\(picked) of \(of) selected").font(.system(size: 12.5)).foregroundStyle(look.dim).frame(maxWidth: .infinity, alignment: .trailing)
        }
    }
}
/** The wide button under such a list. */
struct GoBtn: View {
    let text: String, run: () -> Void
    @Environment(\.look) private var look
    @Environment(\.isEnabled) private var on
    var body: some View {
        Button(action: run) { Text(text).font(.system(size: 15, weight: .bold)).foregroundStyle(on ? look.ink : look.dim).frame(maxWidth: .infinity).frame(height: 46).background(on ? look.accent : look.surfaceHigh, in: .capsule) }.buttonStyle(Press())
    }
}

struct Capitals: View {
    let text: String
    init(_ text: String) { self.text = text }
    @Environment(\.look) private var look
    var body: some View { Text(text.uppercased()).font(.system(size: 12, weight: .bold)).tracking(0.7).foregroundStyle(look.dim).accessibilityLabel(text) }
}

/** The cover of the song that is on, blurred and strong in colour, behind the player. */
struct Ambient: View {
    let url: String
    var strength = 0.55
    @State private var picture: Picture?
    @Environment(\.look) private var look
    var body: some View {
        GeometryReader { page in
            ZStack {
                look.bg
                if let picture {
                    Image(picture: picture).resizable().interpolation(.high).opacity(strength).transition(.opacity)
                }
                RadialGradient(colors: [look.accent.opacity(0.1), .clear], center: .top, startRadius: 0, endRadius: page.size.height * 0.36)
                LinearGradient(stops: [.init(color: look.bg.opacity(0.45), location: 0), .init(color: look.bg.opacity(0.8), location: 0.45), .init(color: look.bg.opacity(0.96), location: 0.78), .init(color: look.bg, location: 1)], startPoint: .top, endPoint: .bottom)
                if let own = design.state.bg, let picture = Drawings.picture(own.src) {
                    Image(picture: picture).resizable().scaledToFill().frame(width: page.size.width, height: page.size.height).clipped()
                    look.bg.opacity(own.dim)
                }
            }.frame(width: page.size.width, height: page.size.height).clipped()
            .task(id: "\(page.size) \(url)") { let next = url.isEmpty ? nil : try? await Pictures.shared.load(url, 64); if !Task.isCancelled { withAnimation(.easeInOut(duration: 0.7)) { picture = next.flatMap { blurred($0, page.size) } } } }
        }
        .ignoresSafeArea().allowsHitTesting(false).accessibilityHidden(true)
    }
    /** Blurred once, at a tenth of the size: a live blur of a whole page is worked out again for every frame anything on it moves, and heats the phone. */
    private func blurred(_ cover: Picture, _ page: CGSize) -> Picture? {
        if page.width < 1 || page.height < 1 { return nil }
        let drawn = ImageRenderer(content: Image(picture: cover).resizable().scaledToFill().frame(width: page.width * 1.7, height: page.height * 1.7).blur(radius: 80, opaque: true).saturation(2).frame(width: page.width, height: page.height).clipped())
        drawn.scale = 0.1
        #if os(macOS)
        return drawn.nsImage
        #else
        return drawn.uiImage
        #endif
    }
}

/** A page over the player. It leaves the tab bar free, and a pull on its top puts it away. */
struct Slide<Content: View>: View {
    let open: Bool, room: CGFloat, close: () -> Void
    @ViewBuilder let content: () -> Content
    @State private var pulled: CGFloat = 0
    @Environment(\.look) private var look
    @Environment(\.accessibilityReduceMotion) private var still
    var body: some View {
        GeometryReader { page in
            VStack(spacing: 0) {
                Capsule().fill(.white.opacity(0.22)).frame(width: 36, height: 5).padding(.top, 11).padding(.bottom, 13).frame(maxWidth: .infinity).contentShape(.rect).onTapGesture(perform: close)
                    .accessibilityElement().accessibilityLabel("Close").accessibilityAddTraits(.isButton).accessibilityAction { close() }
                content().frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top).safeAreaInset(edge: .bottom, spacing: 0) { Color.clear.frame(height: room) }
            }
            .background(look.sheet).clipShape(.rect(topLeadingRadius: 20, topTrailingRadius: 20))
            .overlay(alignment: .top) { UnevenRoundedRectangle(topLeadingRadius: 20, topTrailingRadius: 20).strokeBorder(look.hair, lineWidth: 1).padding(.bottom, -2).allowsHitTesting(false) }
            .padding(.top, 10)
            .offset(y: open ? pulled : page.size.height + 80)
            .simultaneousGesture(DragGesture(minimumDistance: 12).onChanged { if $0.startLocation.y < 74 { pulled = max($0.translation.height, 0) } }.onEnded { _ in
                if pulled > 110 { close() }
                withAnimation(.easeOut(duration: 0.2)) { pulled = 0 }
            })
        }
        .background { Color.black.opacity(open ? 0.35 : 0).ignoresSafeArea().allowsHitTesting(false) }
        .animation(still ? nil : .timingCurve(0.22, 1, 0.36, 1, duration: 0.34), value: open)
        .allowsHitTesting(open).accessibilityHidden(!open)
    }
}

/** The site's small window in the middle: a name to type, a question, or a notice. */
struct Ask {
    var icon = "", title: String, text = ""
    /** What the field starts with; nil when there is nothing to type. */
    var value: String?, hint = "Playlist name"
    /** "Don't show this again": what `run` gets is "yes" when it was ticked. */
    var tick = false
    let button: String
    var danger = false, cancel = true, pink = false
    var no = "Cancel"
    let run: (String) -> Void
    static let pink = Color(red: 1, green: 92 / 255, blue: 122 / 255)
}
struct AskBox: View {
    let ask: Ask, close: () -> Void
    @State private var text = ""
    @State private var ticked = false
    @FocusState private var typing: Bool
    @Environment(\.look) private var look
    var body: some View {
        ZStack {
            Color.black.opacity(0.58).background(.ultraThinMaterial.opacity(0.6)).ignoresSafeArea().onTapGesture { if ask.cancel { close() } }
            VStack(spacing: 0) {
                if !ask.icon.isEmpty { Icon(ask.icon, 24).foregroundStyle(ask.pink ? Ask.pink : look.accent).frame(width: 44, height: 44).background(ask.pink ? Ask.pink.opacity(0.16) : look.soft, in: .circle).padding(.bottom, 13) }
                Text(ask.title).font(.system(size: 17, weight: .bold)).tracking(-0.3).multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
                if !ask.text.isEmpty { Text(ask.text).font(.system(size: 13.5)).lineSpacing(3).foregroundStyle(look.soft58).multilineTextAlignment(.center).padding(.top, 8) }
                if ask.value != nil {
                    TextField("", text: $text, prompt: Text(ask.hint).foregroundStyle(look.dim)).textFieldStyle(.plain).font(.system(size: 16)).focused($typing).onSubmit(finish).padding(.horizontal, 13).frame(height: 44).background(.white.opacity(0.1), in: .rect(cornerRadius: 12)).padding(.top, 14)
                        .accessibilityLabel(ask.hint).accessibilityIdentifier("name").onChange(of: text) { if text.count > 60 { text = String(text.prefix(60)) } }
                }
                if ask.tick {
                    Button { ticked.toggle() } label: { HStack(spacing: 11) { Checkbox(on: ticked, size: 22); Text("Don't show this again").font(.system(size: 14, weight: .medium)); Spacer(minLength: 0) }.padding(.horizontal, 12).frame(height: 44).background(.white.opacity(0.06), in: .rect(cornerRadius: 12)).contentShape(.rect) }
                        .buttonStyle(Press()).accessibilityAddTraits(ticked ? .isSelected : []).padding(.top, 18)
                }
                HStack(spacing: 10) {
                    if ask.cancel { button(ask.no, look.text, .white.opacity(0.1), close) }
                    button(ask.button, ask.pink ? Color(red: 42 / 255, green: 5 / 255, blue: 16 / 255) : ask.danger ? .white : look.ink, ask.pink ? Ask.pink : ask.danger ? Color(red: 0.9, green: 0.28, blue: 0.3) : look.accent, finish).disabled(ask.value != nil && clean.isEmpty).keyboardShortcut(ask.value == nil ? .defaultAction : nil).accessibilityIdentifier("ask-ok")
                }.padding(.top, ask.tick ? 14 : 18)
            }
            .padding(.horizontal, 20).padding(.top, 22).padding(.bottom, 18).frame(maxWidth: 320)
            .background(look.dialog.opacity(0.97), in: .rect(cornerRadius: 20)).overlay { RoundedRectangle(cornerRadius: 20).strokeBorder(.white.opacity(0.12), lineWidth: 1).allowsHitTesting(false) }
            .shadow(color: .black.opacity(0.6), radius: 30, y: 24).padding(24)
        }
        .onAppear { text = ask.value ?? ""; typing = ask.value != nil }.accessibilityAddTraits(.isModal)
    }
    private var clean: String { text.trimmingCharacters(in: .whitespaces) }
    private func finish() { if ask.value != nil, clean.isEmpty { return }; close(); ask.run(ask.tick ? (ticked ? "yes" : "") : clean) }
    private func button(_ text: String, _ ink: Color, _ ground: Color, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { Text(text).font(.system(size: 16, weight: .bold)).tracking(-0.2).foregroundStyle(ink).frame(maxWidth: .infinity).frame(height: 46).background(ground, in: .rect(cornerRadius: 12)) }.buttonStyle(Press())
    }
}
