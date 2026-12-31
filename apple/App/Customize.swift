import Core
import ImageIO
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/** One of everything, for the preview on the Song titles page. */
private let titleSample = Song(["name": "⭐ Artist - Song [V2] [Demo]\n(feat. Feature) (with Friend) (ref. Writer) (prod. Producer)\n(Other name)"])

/** The site's Customize pages, over the settings. */
struct CustomizeScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let page = nav.customize ?? "main"
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                SheetTop(title: page == "main" ? "Customize" : page == "titles" ? "Song titles" : "All buttons", back: (page == "main" ? "Settings" : "Customize", { nav.customize = page == "main" ? nil : "main" })) { nav.settings = false }.padding(.horizontal, -side).padding(.bottom, -14)
                switch page { case "titles": titles; case "all": buttons; default: MainPage() }
            }.upTo(620).padding(.horizontal, side).padding(.bottom, 24).frame(maxWidth: .infinity, alignment: .leading)
        }.id(page).accessibilityIdentifier("customize-\(page)")
    }

    private var titles: some View {
        Group {
            SetGroup("Preview") { Text(songHeading(titleSample, model.titles)).font(.system(size: 16, weight: .semibold)).frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 14) }
            SetGroup("Show in the title") {
                ForEach(titleParts.dropLast()) { part in Switched(label: part.label, note: part.note, on: model.titles.shown(part.id)) { model.setTitlePart(part.id, $0) } }
                Switched(label: "Emoji", note: "Stars and other markers", on: !model.titles.hideEmoji) { model.setFlag("trackerHideEmoji", !$0) }
            }
            VStack(alignment: .leading, spacing: 8) {
                ForEach(titleParts.suffix(1)) { part in Switched(label: part.label, note: part.note, on: model.titles.shown(part.id)) { model.setTitlePart(part.id, $0) }.padding(.horizontal, 14).background(look.surface, in: .rect(cornerRadius: 14)) }
                Foot("Song info always shows the full title and credits.")
            }
        }
    }
    private var buttons: some View {
        ForEach(Design.shared.groups, id: \.id) { group in
            VStack(alignment: .leading, spacing: 7) {
                Capitals(group.name).padding(.leading, 4).accessibilityAddTraits(.isHeader)
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: 10)], spacing: 10) {
                    ForEach(Design.shared.slots.filter { $0.group == group.id }, id: \.id) { slot in
                        Button { design.editing = slot } label: {
                            VStack(spacing: 9) { Sample(slot: slot, conf: design.conf(slot.id), theme: design.state.look, size: 24); Text(slot.label).font(.system(size: 14)).multilineTextAlignment(.center) }
                                .padding(.vertical, 14).padding(.horizontal, 6).frame(maxWidth: .infinity, minHeight: 92).background(look.surface, in: .rect(cornerRadius: 10))
                        }.buttonStyle(Press()).accessibilityIdentifier("slot-\(slot.id)")
                    }
                }
            }
        }
    }
}
private struct Foot: View {
    let text: String
    init(_ text: String) { self.text = text }
    @Environment(\.look) private var look
    var body: some View { Text(text).font(.system(size: 12.5)).foregroundStyle(look.dim).padding(.horizontal, 4).fixedSize(horizontal: false, vertical: true) }
}
/** An icon as a theme or a choice would draw it, for the lists to pick from. */
private struct Sample: View {
    let slot: Slot, conf: DesignSlot?, theme: DesignLook, size: CGFloat
    var body: some View { Drawn(slot: slot, base: Design.shared.base(slot.id, conf, theme), ink: conf?.ink).frame(width: size, height: size).inked(conf?.color.map(Color.init(hex:))).accessibilityHidden(true) }
}
private struct SoftButton: View {
    let text: String, run: () -> Void
    @Environment(\.look) private var look
    var body: some View { Button(action: run) { SoftLabel(text: text) }.buttonStyle(Press()) }
}
private struct SoftLabel: View {
    let text: String
    @Environment(\.look) private var look
    var body: some View { Text(text).font(.system(size: 14, weight: .semibold)).padding(.horizontal, 16).frame(minHeight: 44).background(look.surfaceHigh, in: .rect(cornerRadius: 10)).contentShape(.rect) }
}

private struct MainPage: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @State private var photo: PhotosPickerItem?
    var body: some View {
        let now = design.state.look, own = design.state.mine.firstIndex { $0.look.id == now.id }
        SetGroup("Buttons") {
            GoRow(label: "Player", note: "Tap the pencil above any button to change it") { start("player") }.accessibilityIdentifier("pencils-player")
            GoRow(label: "Menu", note: "Eras, Search, Mix and the rest") { start("menu") }
            GoRow(label: "Song options", note: "The list behind the three dots") { start("options") }
            GoRow(label: "All buttons", note: "Every icon in one list") { nav.customize = "all" }.accessibilityIdentifier("all-buttons")
        }
        SetGroup("Text") { GoRow(label: "Song titles", note: "Features, producers, version numbers and other names") { nav.customize = "titles" }.accessibilityIdentifier("song-titles") }
        VStack(alignment: .leading, spacing: 7) {
            Capitals("Themes").padding(.leading, 4).accessibilityAddTraits(.isHeader)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 130), spacing: 10)], spacing: 10) {
                ForEach(Design.shared.themes, id: \.id) { theme in tile(theme) { design.change("\(theme.name) is on") { $0.look = theme } }.accessibilityIdentifier("theme-\(theme.id)") }
                ForEach(design.state.mine, id: \.look.id) { set in tile(set.look) { design.change("\(set.look.name) is on") { $0.set = set } } }
            }
        }
        if now.pack != nil { yeat(now) }
        VStack(alignment: .leading, spacing: 10) {
            SetGroup("Edit this theme") {
                swatch("Accent", \.accent); swatch("Background color", \.bg); swatch("Panels", \.panel); swatch("Text", \.text)
                pick("Font", now.font, Design.shared.fonts) { $0.look.font = $1 }
                pick("Icon style", now.icons, Design.shared.styles) { $0.look.icons = $1 }
                pick("Play button", now.shape, Design.shared.buttons) { $0.look.shape = $1 }
                slider("Artwork corners", now.corners, 0...50) { $0.look.corners = $1 }
            }
            if let picked = now.colors, readable(picked) != picked { Foot("Adjusted a little so everything stays readable.") }
            Rows {
                if let own { SoftButton(text: "Save changes") { design.change("Theme updated") { $0.mine[own] = $0.set } } }
                SoftButton(text: "Save as a new theme") {
                    nav.ask = Ask(title: "Save theme", text: "Keeps these colors, your icons and your background picture.", value: "", hint: "Theme name", button: "Save") { name in
                        design.change("Theme saved") { $0.look.id = "mine-\(Int(Date().timeIntervalSince1970 * 1000))"; $0.look.name = name; $0.mine.append($0.set) }
                    }
                }
                if let own { SoftButton(text: "Delete theme") { design.change("Theme deleted") { $0.mine.remove(at: own); $0.look.id = "custom"; $0.look.name = "Custom" } } }
            }
        }
        VStack(alignment: .leading, spacing: 10) {
            if let bg = design.state.bg { SetGroup("Background picture") { slider("Darken", bg.dim * 100, 0...95) { $0.bg?.dim = $1 / 100 } } } else { Capitals("Background picture").padding(.leading, 4) }
            Rows {
                PhotosPicker(selection: $photo, matching: .images) { SoftLabel(text: design.state.bg == nil ? "Choose a picture" : "Change picture") }.buttonStyle(Press())
                if design.state.bg != nil { SoftButton(text: "Remove") { design.change("Background removed") { $0.bg = nil } } }
            }
        }
        .onChange(of: photo) {
            guard let picked = photo else { return }
            photo = nil
            Task {
                guard let src = await shrunk(picked, 1600, png: false) else { model.say("That file couldn't be opened as a picture. Try a PNG or JPG."); return }
                design.change("Background set") { $0.bg = DesignPicture(src: src, dim: $0.bg?.dim ?? 0.6) }
            }
        }
        VStack(alignment: .leading, spacing: 10) {
            SoftButton(text: "Reset to the normal look") { design.change("Back to the normal look. Your saved themes are still here.") { $0.set = DesignSet() } }
            Foot(design.problem ?? (model.username != nil ? "Your design follows your account to every device you log in on. Pictures you upload or draw are stored encrypted with it."
                : "Your design is saved in this app only. Nothing you upload or draw leaves your device. Log in to use it on your other devices."))
        }
    }
    private func start(_ area: String) {
        if area == "options", model.current == nil { model.say("Play a song first, or use All buttons"); return }
        if !nav.desk { nav.home() }; design.pencils = area
    }
    private func tile(_ theme: DesignLook, _ run: @escaping () -> Void) -> some View {
        let shown = theme.colors.map(Palette.init) ?? Palette.of(model.artist), on = design.state.look.id == theme.id
        return Button(action: run) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 10) { ForEach(["previous", "play", "next"], id: \.self) { Sample(slot: Design.shared.slot($0), conf: nil, theme: theme, size: 24) } }.foregroundStyle(shown.accent)
                Text(theme.name).font(.system(size: 14, weight: .semibold)).fontDesign(Designer.fontDesign(theme.font)).fontWidth(Designer.fontWidth(theme.font)).foregroundStyle(shown.text).multilineTextAlignment(.leading)
            }.padding(14).frame(maxWidth: .infinity, alignment: .leading).background(shown.bg, in: .rect(cornerRadius: 10)).overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(on ? shown.accent : look.hair, lineWidth: on ? 2 : 1) }
        }.buttonStyle(Press()).accessibilityAddTraits(on ? .isSelected : [])
    }
    @ViewBuilder private func yeat(_ now: DesignLook) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Capitals("Yeat play button").padding(.leading, 4)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: 10)], spacing: 10) {
                ForEach(["wheel", "shutter", "chain", "bell", "circle"], id: \.self) { id in
                    kit(id == "circle" ? "Plain" : Design.shared.buttons.first { $0.id == id }?.name ?? "", now.shape == id) { design.change("Play button changed") { $0.look.shape = id } } art: {
                        ZStack {
                            if let ring = Design.shared.rings[id] { Drawings.path(ring).fill(look.text, style: FillStyle(eoFill: true)).box24(52); Circle().fill(look.sheet).frame(width: 27.3, height: 27.3); Circle().fill(look.text).frame(width: 23.4, height: 23.4) }
                            else if id == "bell" { Drawings.path(Design.shared.bell).fill(look.text).box24(52) } else { Circle().fill(look.text).frame(width: 47.7, height: 47.7) }
                            Drawings.path("M10.3 8.9v6.2l5-3.1z").fill(look.sheet).box24(52)
                        }.frame(width: 52, height: 52)
                    }
                }
            }
        }
        VStack(alignment: .leading, spacing: 7) {
            Capitals("Yeat skip buttons").padding(.leading, 4)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: 10)], spacing: 10) {
                ForEach(Design.shared.skips, id: \.id) { skip in
                    kit(skip.name, now.skip == skip.id) { design.change("Skip buttons changed") { $0.look.skip = skip.id } } art: {
                        HStack(spacing: 12) {
                            ForEach([(skip.back, "previous"), (skip.next, "next")], id: \.1) { shape, slot in Drawn(slot: Design.shared.slot(slot), base: shape.isEmpty ? DesignBase("style", "default") : DesignBase("shape", shape)).frame(width: 30, height: 30) }
                        }.frame(height: 52)
                    }
                }
            }
        }
    }
    private func kit<Art: View>(_ name: String, _ on: Bool, _ run: @escaping () -> Void, @ViewBuilder art: () -> Art) -> some View {
        let art = art()
        return Button(action: run) { VStack(spacing: 8) { art; Text(name).font(.system(size: 14)) }.padding(.vertical, 12).frame(maxWidth: .infinity, minHeight: 104).background(.white.opacity(0.06), in: .rect(cornerRadius: 10)).overlay { if on { RoundedRectangle(cornerRadius: 10).strokeBorder(look.accent, lineWidth: 2) } } }.buttonStyle(Press()).accessibilityAddTraits(on ? .isSelected : [])
    }
    private func swatch(_ label: String, _ part: WritableKeyPath<DesignColors, String>) -> some View {
        let colors = design.state.look.colors ?? DesignColors(accent: look.accent.hex, bg: look.bg.hex, text: look.text.hex, panel: look.sheet.hex)
        return ColorPicker(selection: Binding(get: { Color(hex: colors[keyPath: part]) }, set: { new in design.edit { var next = colors; next[keyPath: part] = new.hex; $0.look.colors = next } }), supportsOpacity: false) { RowText(label: label) }.frame(minHeight: 52)
    }
    private func pick(_ label: String, _ value: String, _ list: [Named], _ set: @escaping (inout DesignState, String) -> Void) -> some View {
        PickRow(label: label, value: value, choices: list.map { ($0.id, $0.name) }) { new in design.edit { set(&$0, new) } }
    }
    private func slider(_ label: String, _ value: Double, _ range: ClosedRange<Double>, _ set: @escaping (inout DesignState, Double) -> Void) -> some View {
        HStack(spacing: 14) { RowText(label: label); Slider(value: Binding(get: { value }, set: { new in design.edit { set(&$0, new.rounded()) } }), in: range).frame(maxWidth: 190).accessibilityLabel(label) }.frame(minHeight: 52)
    }
}
private extension View {
    /** A drawing made in a box of 24, at another size. */
    func box24(_ size: CGFloat) -> some View { frame(width: 24, height: 24, alignment: .topLeading).scaleEffect(size / 24).frame(width: size, height: size) }
}
/** Buttons side by side, which go on in a new row where there is no room. */
private struct Rows: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { let all = places(proposal.width ?? 320, subviews); return CGSize(width: proposal.width ?? 320, height: all.last.map { $0.maxY } ?? 0) }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) { for (view, box) in zip(subviews, places(bounds.width, subviews)) { view.place(at: CGPoint(x: bounds.minX + box.minX, y: bounds.minY + box.minY), proposal: .unspecified) } }
    private func places(_ width: CGFloat, _ views: Subviews) -> [CGRect] {
        var x: CGFloat = 0, y: CGFloat = 0, tall: CGFloat = 0
        return views.map { view in
            let size = view.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width { x = 0; y += tall + 8; tall = 0 }
            defer { x += size.width + 8; tall = max(tall, size.height) }
            return CGRect(origin: CGPoint(x: x, y: y), size: size)
        }
    }
}

/** A chosen photo, made small, as the address the site saves pictures under. Nil when it is no picture. */
private func shrunk(_ item: PhotosPickerItem, _ longest: Int, png: Bool) async -> String? {
    guard let data = try? await item.loadTransferable(type: Data.self), let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    let options = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: longest] as [CFString: Any]
    return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary).flatMap { address($0, png: png) }
}
private func address(_ image: CGImage, png: Bool) -> String? {
    let out = NSMutableData()
    guard let file = CGImageDestinationCreateWithData(out, (png ? UTType.png : .jpeg).identifier as CFString, 1, nil) else { return nil }
    CGImageDestinationAddImage(file, image, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
    return CGImageDestinationFinalize(file) ? "data:image/\(png ? "png" : "jpeg");base64," + (out as Data).base64EncodedString() : nil
}

// MARK: pencils over the real page

private let dark = Color(red: 28 / 255, green: 32 / 255, blue: 34 / 255), pale = Color(red: 243 / 255, green: 245 / 255, blue: 245 / 255), night = Color(red: 20 / 255, green: 23 / 255, blue: 26 / 255)

/** The song menu, for as long as its buttons are being changed. */
struct PencilLayer: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        if design.pencils == "options", let song = model.current {
            VStack { Spacer(minLength: 0); SongActions(song: song).frame(height: SongActions.tall(song, nil)).frame(maxWidth: nav.desk ? 360 : .infinity).background { look.sheet.clipShape(.rect(topLeadingRadius: 20, topTrailingRadius: 20)).ignoresSafeArea() } }.background(.black.opacity(0.35)).allowsHitTesting(false)
        }
    }
}
struct Pencils: View {
    let spots: [(slot: String, box: Anchor<CGRect>)]
    @Environment(Nav.self) private var nav
    var body: some View {
        GeometryReader { page in
            let area = design.pencils ?? "", all = Design.shared.slots.filter { $0.group == area }
            Color.black.opacity(0.28).ignoresSafeArea().contentShape(.rect).onTapGesture {}
            ForEach(all, id: \.id) { slot in
                if let mark = spots.lazy.filter({ $0.slot == slot.id }).map({ page[$0.box] }).first(where: { CGRect(origin: .zero, size: page.size).insetBy(dx: -1, dy: -1).contains($0) }) {
                    let above = area == "player", wide = area == "options" ? (nav.desk ? 336 : page.size.width - 24) : max(mark.width, 44), high = max(mark.height, 44), lift: CGFloat = above ? 18 : 0
                    Button { design.editing = slot } label: {
                        ZStack(alignment: .topLeading) {
                            RoundedRectangle(cornerRadius: 10).strokeBorder(.white.opacity(0.5), style: StrokeStyle(lineWidth: 1, dash: [4, 3])).padding(.top, lift)
                            Icon("edit", 14).foregroundStyle(night).frame(width: 22, height: 22).background(pale, in: .rect(cornerRadius: 6))
                                .offset(x: area == "options" ? mark.midX - (page.size.width - wide) / 2 + 5 : above ? wide / 2 - 11 : wide / 2 + 5, y: above ? 0 : -5)
                        }.frame(width: wide, height: high + lift).contentShape(.rect)
                    }.buttonStyle(Press()).position(x: area == "options" ? page.size.width / 2 : mark.midX, y: mark.midY - lift / 2).accessibilityLabel("Change \(slot.label)").accessibilityIdentifier("pencil-\(slot.id)")
                }
            }
            HStack(spacing: 16) {
                Text("Tap a pencil to change that button").font(.system(size: 15)).foregroundStyle(pale).lineLimit(2)
                Spacer(minLength: 0)
                Button { design.pencils = nil; nav.settings = true; nav.customize = "main" } label: { Text("Done").font(.system(size: 15, weight: .bold)).foregroundStyle(night).padding(.horizontal, 20).frame(height: 44).background(pale, in: .rect(cornerRadius: 9)) }.buttonStyle(Press()).accessibilityIdentifier("pencils-done")
            }
            .padding(.leading, 16).padding([.vertical, .trailing], 8).background(dark, in: .rect(cornerRadius: 12)).shadow(color: .black.opacity(0.5), radius: 14, y: 8).padding(.horizontal, 10).frame(maxWidth: 440)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: area == "player" ? .bottom : .top).padding(.vertical, 10)
        }.accessibilityAddTraits(.isModal)
    }
}

// MARK: the button editor

private enum Mark {
    case line([CGPoint], Color, CGFloat, rub: Bool), wipe
}
/** What was drawn on a button. It is kept as a picture; the strokes since then lie on top, so each can be taken back. */
private struct Sketch: View {
    let under: String?, marks: [Mark]
    var body: some View {
        let picture = under.flatMap(Drawings.picture), from = marks.lastIndex { if case .wipe = $0 { true } else { false } }
        Canvas { context, size in
            context.drawLayer { page in
                page.scaleBy(x: size.width / 384, y: size.height / 384)
                if from == nil, let picture { page.draw(Image(picture: picture), in: CGRect(x: 0, y: 0, width: 384, height: 384)) }
                for mark in marks[(from ?? 0)...] {
                    guard case .line(let points, let color, let wide, let rub) = mark, let first = points.first else { continue }
                    page.blendMode = rub ? .destinationOut : .normal
                    var path = Path(); path.move(to: first)
                    if points.count == 1 { path.addLine(to: CGPoint(x: first.x + 0.01, y: first.y)) }
                    for point in points.dropFirst() { path.addLine(to: point) }
                    page.stroke(path, with: .color(rub ? .black : color), style: StrokeStyle(lineWidth: wide, lineCap: .round, lineJoin: .round))
                }
            }
        }
    }
}

struct ButtonEditor: View {
    private let first: Slot
    @State private var slot: Slot
    @State private var drafts: [String: DesignSlot]
    @State private var marks: [Mark] = []
    @State private var tab = "icons"
    @State private var rub = false
    @State private var pen = Color(hex: "#ff4438")
    @State private var wide = 22.0
    @State private var problem = ""
    @State private var asked = false
    @State private var photo: PhotosPickerItem?
    @Environment(\.look) private var look
    init(slot: Slot) { first = slot; _slot = State(initialValue: slot); _drafts = State(initialValue: [slot.id: design.conf(slot.id) ?? DesignSlot()]) }

    private var draft: DesignSlot { drafts[slot.id] ?? DesignSlot() }
    private var base: DesignBase { Design.shared.base(slot.id, draft, design.state.look) }
    private func set(_ change: (inout DesignSlot) -> Void) { asked = false; problem = ""; var next = draft; change(&next); drafts[slot.id] = next }

    var body: some View {
        ZStack {
            Color.black.opacity(0.6).ignoresSafeArea().onTapGesture { close() }
            ScrollView {
                VStack(spacing: 0) {
                    HStack {
                        Text(slot.label).font(.system(size: 20, weight: .bold)).accessibilityAddTraits(.isHeader)
                        Spacer()
                        Button(action: close) { Image("close").resizable().renderingMode(.template).frame(width: 20, height: 20).frame(width: 44, height: 44).contentShape(.rect) }.buttonStyle(Press()).padding(.trailing, -10).accessibilityLabel("Close without saving").keyboardShortcut(.cancelAction)
                    }
                    if !slot.pair.isEmpty { segments([first.id, first.pair].map(Design.shared.slot).sorted { $0.id > $1.id }.map { ($0.id, $0.label) }, slot.id) { id in keepInk(); slot = Design.shared.slot(id); if drafts[id] == nil { drafts[id] = design.conf(id) ?? DesignSlot() } } }
                    stage
                    segments([("icons", "Icons"), ("upload", "Upload"), ("draw", "Draw"), ("look", "Style")], tab) { tab = $0 }
                    panel.frame(maxWidth: .infinity, alignment: .leading)
                    if !problem.isEmpty { Text(problem).font(.system(size: 14)).foregroundStyle(Color(red: 1, green: 167 / 255, blue: 159 / 255)).frame(maxWidth: .infinity, alignment: .leading).padding(.top, 6) }
                    HStack(spacing: 10) {
                        Button { marks = []; set { $0 = DesignSlot() } } label: { Text("Reset button").fontWeight(.semibold).padding(.horizontal, 14).frame(height: 44).contentShape(.rect) }.buttonStyle(Press())
                        Spacer(minLength: 0)
                        Button(action: save) { Text("Save").fontWeight(.bold).foregroundStyle(night).frame(maxWidth: 200).frame(height: 44).background(pale, in: .rect(cornerRadius: 9)) }.buttonStyle(Press()).accessibilityIdentifier("editor-save")
                    }.font(.system(size: 15)).padding(.top, 12)
                }.padding(.horizontal, 16).padding(.vertical, 14)
            }
            .scrollDisabled(tab == "draw").scrollBounceBehavior(.basedOnSize).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: 440).background(dark, in: .rect(cornerRadius: 16)).padding(.horizontal, 8)
        }
        .foregroundStyle(pale).tint(pale).fontDesign(.default).fontWidth(.standard).accessibilityAddTraits(.isModal)
        .onChange(of: photo) {
            guard let picked = photo else { return }
            let id = slot.id
            photo = nil
            Task { if let src = await shrunk(picked, 256, png: true) { drafts[id, default: DesignSlot()].base = DesignBase("img", src); problem = "" } else { problem = "That file couldn't be opened as a picture. Try a PNG or JPG." } }
        }
    }

    private var stage: some View {
        let solid = (slot.id == "play" || slot.id == "pause") && design.state.look.shape != "none"
        let tone = switch slot.tone { case "green": look.accent; case "bg": solid ? look.bg : look.text; case "accent-ink": look.ink; case "dim": look.dim; default: look.text }
        let color = draft.color.map(Color.init(hex:)) ?? (draft.fill == true ? nil : draft.bg.map { Color(hex: inkOn($0)) }) ?? tone
        return ZStack {
            draft.bg.map(Color.init(hex:)) ?? (solid ? look.text : look.bg)
            Drawn(slot: slot, base: base).foregroundStyle(color)
            Sketch(under: draft.ink, marks: marks)
        }
        .frame(width: 240, height: 240).clipShape(.rect(cornerRadius: 14)).overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(Color(hex: "#3a4043"), lineWidth: 1).allowsHitTesting(false) }
        .contentShape(.rect)
        .gesture(DragGesture(minimumDistance: 0).onChanged { drag in
            let at = CGPoint(x: drag.location.x * 384 / 240, y: drag.location.y * 384 / 240)
            asked = false; problem = ""
            if drag.translation == .zero || marks.isEmpty { marks.append(.line([at], pen, wide, rub: rub)) }
            else if case .line(let points, let color, let wide, let rub) = marks.last! { marks[marks.count - 1] = .line(points + [at], color, wide, rub: rub) }
        }, isEnabled: tab == "draw")
        .accessibilityElement().accessibilityLabel("Drawing area").accessibilityIdentifier("stage")
    }

    @ViewBuilder private var panel: some View {
        switch tab {
        case "upload":
            VStack(alignment: .leading, spacing: 4) {
                PhotosPicker(selection: $photo, matching: .images) { label(base.t == "img" ? "Choose another picture" : "Choose a picture") }.buttonStyle(Press()).padding(.vertical, 10)
                if base.t == "img" { fill }
                hint("PNGs with a see-through background look best. You can draw on top of it after.")
            }
        case "draw":
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 6) {
                    segments([("pencil", "Pencil"), ("eraser", "Eraser")], rub ? "eraser" : "pencil", pad: 0) { rub = $0 == "eraser" }
                    Button { if !marks.isEmpty { marks.removeLast() } } label: { label("Undo", 12) }.buttonStyle(Press()).keyboardShortcut("z")
                    Button { marks.append(.wipe) } label: { label("Clear", 12) }.buttonStyle(Press())
                }
                HStack(spacing: 0) {
                    ForEach(["#ffffff", "#111111", "#ff4438", "#ff9a4a", "#ffd84a", "#4ce364", "#5cc8ff"], id: \.self) { color in
                        Button { pen = Color(hex: color); rub = false } label: { Circle().fill(Color(hex: color)).strokeBorder(Color(hex: "#6a7274"), lineWidth: 1).frame(width: 26, height: 26).padding(4).overlay { if pen.hex == color { Circle().strokeBorder(.white, lineWidth: 2) } }.frame(maxWidth: .infinity, minHeight: 44).contentShape(.rect) }.buttonStyle(Press()).accessibilityLabel("Pencil color \(color)")
                    }
                    ColorPicker("Any pencil color", selection: Binding(get: { pen }, set: { pen = $0; rub = false }), supportsOpacity: false).labelsHidden()
                }
                range("Pencil size", $wide, 4...80)
                if slot.button { fill }
                Button { set { $0.base = base.t == "blank" ? nil : DesignBase("blank") } } label: { label(base.t == "blank" ? "Bring the icon back" : "Hide the icon and draw from scratch") }.buttonStyle(Press())
            }
        case "look":
            VStack(alignment: .leading, spacing: 0) {
                color("Icon color", draft.color ?? "#ffffff") { new in set { $0.color = new } }
                if slot.button { color("Button color", draft.bg ?? "#222222") { new in set { $0.bg = new } } }
                range("Size", Binding(get: { (draft.size ?? 1) * 100 }, set: { new in set { $0.size = new.rounded() == 100 ? nil : new.rounded() / 100 } }), 50...180)
                Button { set { $0.color = nil; $0.bg = nil; $0.size = nil } } label: { label("Use the theme's color and size") }.buttonStyle(Press()).padding(.vertical, 10)
            }
        default:
            // the drawing area stays on screen while this list is looked through
            ScrollView {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 48), spacing: 6)], spacing: 6) {
                    ForEach(Design.shared.styles, id: \.id) { option(DesignBase("style", $0.id), $0.name) }
                    ForEach(Design.shared.shapes, id: \.id) { option(DesignBase("shape", $0.id), $0.name) }
                }
            }.frame(height: 210)
        }
    }
    private func option(_ value: DesignBase, _ name: String) -> some View {
        let on = base == value
        return Button {
            // choosing what the theme already uses means "follow the theme" again
            set { $0.base = value == Design.shared.base(slot.id, nil, design.state.look) ? nil : value }
        } label: { Drawn(slot: slot, base: value).frame(width: 24, height: 24).frame(maxWidth: .infinity).frame(height: 48).background(Color(hex: "#272c2f"), in: .rect(cornerRadius: 10)).overlay { if on { RoundedRectangle(cornerRadius: 10).strokeBorder(.white, lineWidth: 2) } } }
            .buttonStyle(Press()).accessibilityLabel(name).accessibilityAddTraits(on ? .isSelected : []).accessibilityIdentifier("base-\(value.v ?? "")")
    }
    private var fill: some View { Toggle(isOn: Binding(get: { draft.fill == true }, set: { new in set { $0.fill = new ? true : nil } })) { Text("Fill the whole button").font(.system(size: 15)) }.toggleStyle(SiteSwitch(look: .green)).frame(minHeight: 46) }
    private func label(_ text: String, _ pad: CGFloat = 16) -> some View { Text(text).font(.system(size: 14, weight: .semibold)).padding(.horizontal, pad).frame(minHeight: 44).background(Color(hex: "#34393c"), in: .rect(cornerRadius: 10)).contentShape(.rect) }
    private func hint(_ text: String) -> some View { Text(text).font(.system(size: 14)).foregroundStyle(Color(hex: "#b9c0c2")).fixedSize(horizontal: false, vertical: true) }
    private func range(_ name: String, _ value: Binding<Double>, _ range: ClosedRange<Double>) -> some View { HStack(spacing: 16) { Text(name).font(.system(size: 15)); Spacer(minLength: 0); Slider(value: value, in: range).frame(maxWidth: 220).accessibilityLabel(name) }.frame(minHeight: 46) }
    private func color(_ name: String, _ value: String, _ run: @escaping (String) -> Void) -> some View { ColorPicker(selection: Binding(get: { Color(hex: value) }, set: { run($0.hex) }), supportsOpacity: false) { Text(name).font(.system(size: 15)) }.frame(minHeight: 46) }
    private func segments(_ list: [(id: String, name: String)], _ now: String, pad: CGFloat = 10, _ run: @escaping (String) -> Void) -> some View {
        HStack(spacing: 3) {
            ForEach(list, id: \.id) { one in
                Button { run(one.id) } label: { Text(one.name).font(.system(size: 14, weight: .semibold)).foregroundStyle(one.id == now ? .white : Color(hex: "#b9c0c2")).frame(maxWidth: .infinity).frame(height: 40).background(one.id == now ? Color(hex: "#3a4043") : .clear, in: .rect(cornerRadius: 8)).contentShape(.rect) }.buttonStyle(Press()).accessibilityAddTraits(one.id == now ? .isSelected : []).accessibilityIdentifier("tab-\(one.id)")
            }
        }.padding(3).background(Color(hex: "#121517"), in: .rect(cornerRadius: 10)).padding(.vertical, pad)
    }

    /** Turns the strokes into the picture that is saved with the button. */
    private func keepInk() {
        if marks.isEmpty { return }
        let page = ImageRenderer(content: Sketch(under: draft.ink, marks: marks).frame(width: 384, height: 384))
        page.isOpaque = false
        let image = page.cgImage
        drafts[slot.id, default: DesignSlot()].ink = image.flatMap { blank($0) ? nil : address($0, png: true) }
        marks = []
    }
    private func blank(_ image: CGImage) -> Bool {
        var pixels = [UInt8](repeating: 0, count: 96 * 96 * 4)
        guard let page = CGContext(data: &pixels, width: 96, height: 96, bitsPerComponent: 8, bytesPerRow: 96 * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
        page.draw(image, in: CGRect(x: 0, y: 0, width: 96, height: 96))
        return !stride(from: 3, to: pixels.count, by: 4).contains { pixels[$0] > 0 }
    }
    private func save() {
        keepInk()
        let edits = drafts
        design.edit { state in for (id, one) in edits { state.slots[id] = one.isEmpty ? nil : one } }
        design.save()
        design.editing = nil
    }
    private func close() {
        let dirty = !marks.isEmpty || drafts.contains { $0.value != design.conf($0.key) ?? DesignSlot() }
        if dirty, !asked { asked = true; problem = "Not saved yet. Tap Save to keep it, or close again to throw it away."; return }
        design.editing = nil
    }
}
