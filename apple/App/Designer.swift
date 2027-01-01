import Core
import SwiftUI

/** What the listener made of the app's look: on this device, and in the account when somebody is logged in. */
@MainActor @Observable final class Designer {
    private(set) var state = DesignState()
    /** The part of the app whose buttons carry pencils now. */
    var pencils: String?
    /** The button being changed. */
    var editing: Slot?
    @ObservationIgnored private var saving: Task<Void, Never>?
    /** Off when the saved design could not be read, so that it is not written over. */
    @ObservationIgnored private var keeps = true
    /** Why the account does not have this design. */
    private(set) var problem: String?
    @ObservationIgnored private var sync = DesignSync()
    /** How often a design from the account came in the place of the one here. */
    @ObservationIgnored private var swaps = 0
    @ObservationIgnored private let file = URL.applicationSupportDirectory.appending(path: "design.json")

    init() {
        guard let data = try? Data(contentsOf: file) else { keeps = !FileManager.default.fileExists(atPath: file.path); return }
        guard let raw = try? JSONSerialization.jsonObject(with: data) else {
            // kept, so that a damaged design is not written over
            try? FileManager.default.moveItem(at: file, to: file.deletingLastPathComponent().appending(path: "design-damaged-\(Int(Date().timeIntervalSince1970)).json"))
            return
        }
        state = Design.shared.clean(raw)
        sync = designSync(inFile: raw)
    }

    /** Changes what is on screen now and saves it a moment later, so a finger on a slider does not write a file at every step. */
    func edit(_ change: (inout DesignState) -> Void) {
        change(&state)
        let now = moment()
        sync.changed = now == sync.changed ? now + 1 : now
        saving?.cancel()
        saving = Task { try? await Task.sleep(for: .milliseconds(400)); if !Task.isCancelled { save() } }
        followSoon()
    }
    func change(_ message: String, _ change: (inout DesignState) -> Void) {
        let before = state, turn = swaps
        edit(change)
        // not over a design that came from the account since then: its saved themes would count as deleted
        if !message.isEmpty { model.say(message, "Undo") { [self] in if swaps == turn { edit { $0 = before } } } }
    }
    func save() {
        if saving == nil { return }
        saving?.cancel(); saving = nil
        guard keeps else { model.say("Couldn't save your design: the old one can't be read."); return }
        write(state, sync)
    }
    @discardableResult private func write(_ state: DesignState, _ sync: DesignSync) -> Bool {
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try designFile(state, sync).write(to: file, options: .atomic)
            return true
        } catch { model.say("Couldn't save your design. Is the storage full?"); return false }
    }

    // ---- the account ----
    @ObservationIgnored private var soon: Task<Void, Never>?
    @ObservationIgnored private var following: Task<Void, Never>?
    private func moment() -> Double { (Date().timeIntervalSince1970 * 1000).rounded() }
    /** The design is never swapped under somebody's pencil, or while a slider still moves. */
    private var busy: Bool { saving != nil || pencils != nil || editing != nil }
    private func followSoon(_ wait: Double = 1.5) {
        if model.username == nil { return }
        soon?.cancel()
        soon = Task { try? await Task.sleep(for: .seconds(wait)); if !Task.isCancelled { await follow() } }
    }
    /** Brings this device and the account to the same design (Core/DesignSync). One at a time, each after the one before it. */
    func follow() async {
        let before = following
        let mine = Task { await before?.value; for _ in 0..<3 { if !(await followOnce()) { return } } }
        following = mine
        await mine.value
    }
    /** True when another device was faster and it has to be done again. Nothing is ever sent when reading failed. */
    private func followOnce() async -> Bool {
        guard keeps, let user = await model.account() else { return false }
        if busy { followSoon(4); return false }
        let known = sync.user == user && sync.rev > 0
        let reply = await model.site.send("/api/me/design\(known ? "?rev=\(sync.rev)" : "")")
        guard reply.ok, let theirs = await Task.detached(operation: { DesignReply(reply.text) }).value, await model.account() == user else { return false }
        if busy { followSoon(4); return false }
        let met = Design.shared.meet(state, sync, user: user, hasLyrics: model.hasLyricsLook, theirs, now: moment())
        if met.state != state || met.sync != sync {
            // saved first: if that fails, this device goes on with what it had
            guard write(met.state, met.sync) else { return false }
            if met.state != state { swaps += 1; state = met.state }
            sync = met.sync
        }
        if let lyrics = met.lyrics { model.follow(lyrics) }
        guard met.send else { problem = nil; return false }

        let (sent, at, lyrics, now) = (state, sync, model.designLyrics, moment())
        let (text, size) = await Task.detached { designUpload(sent, lyrics, at, now: now) }.value
        guard await model.account() == user else { return false }
        let answer = size > designLimit ? Reply(status: 413, text: "") : await model.site.send("/api/me/design", text: text, method: "PUT")
        if answer.status == 413 {
            if problem == nil { model.say(tooBig(size)) }
            problem = tooBig(size)
            return false
        }
        problem = nil
        if answer.status == 409 { return true }
        guard answer.ok, sync.user == at.user else { return false }
        sync = sync.sent(sent, at: at, rev: (answer.json["rev"] as? NSNumber)?.intValue ?? at.rev + 1)
        write(state, sync)
        return false
    }

    func conf(_ slot: String) -> DesignSlot? { state.slots[slot] }
    func base(_ slot: String) -> DesignBase { Design.shared.base(slot, conf(slot), state.look) }
    /** The colour of a button's ground, when the listener chose one. */
    func ground(_ slot: String) -> Color? { conf(slot)?.bg.map(Color.init(hex:)) }
    func ink(_ slot: String) -> Color? { conf(slot).flatMap { conf in (conf.color ?? (conf.fill == true ? nil : conf.bg.map(inkOn))).map(Color.init(hex:)) } }
    /** A picture that fills the whole button, in place of its icon. */
    func filling(_ slot: String) -> Bool { conf(slot).map { $0.fill == true && Design.shared.slot(slot).button && ($0.base?.t == "img" || $0.ink != nil) } ?? false }
    var fontDesign: Font.Design { Self.fontDesign(state.look.font) }
    var fontWidth: Font.Width { Self.fontWidth(state.look.font) }
    static func fontDesign(_ font: String) -> Font.Design { switch font { case "rounded": .rounded; case "serif": .serif; case "mono": .monospaced; default: .default } }
    static func fontWidth(_ font: String) -> Font.Width { font == "narrow" ? .condensed : .standard }
}
@MainActor let design = Designer()

extension Color {
    init(hex: String) { let c = rgb(hex); self.init(red: c[0] / 255, green: c[1] / 255, blue: c[2] / 255) }
    var hex: String { let c = resolve(in: EnvironmentValues()); return Core.hex([c.red, c.green, c.blue].map { Double(min(max($0, 0), 1)) * 255 }) }
}

/** Paths and pictures that were read once. */
@MainActor enum Drawings {
    private static var paths: [String: Path] = [:]
    private static let pictures = NSCache<NSString, Picture>()
    static func path(_ d: String) -> Path {
        if let known = paths[d] { return known }
        var path = Path()
        for step in svgPath(d) {
            switch step {
            case .move(let x, let y): path.move(to: CGPoint(x: x, y: y))
            case .line(let x, let y): path.addLine(to: CGPoint(x: x, y: y))
            case .curve(let a, let b, let c, let d, let e, let f): path.addCurve(to: CGPoint(x: e, y: f), control1: CGPoint(x: a, y: b), control2: CGPoint(x: c, y: d))
            case .close: path.closeSubpath()
            }
        }
        paths[d] = path
        return path
    }
    /** From a data: address, or from the bare letters of one. */
    static func picture(_ text: String) -> Picture? {
        if let known = pictures.object(forKey: text as NSString) { return known }
        guard let data = Data(base64Encoded: String(text[(text.firstIndex(of: ",").map { text.index(after: $0) } ?? text.startIndex)...])), let made = Picture(data: data) else { return nil }
        pictures.setObject(made, forKey: text as NSString)
        return made
    }
    static var metal: Image? { picture(Design.shared.metal).map(Image.init(picture:)) }
}

/** An icon drawn from what the site's Customize knows: a style of the usual icon, a shape, a picture, and what was drawn on top. */
struct Drawn: View {
    let slot: Slot, base: DesignBase
    var ink: String?
    var body: some View {
        let style = base.t == "style" ? base.v ?? "default" : "default"
        let shapes = base.t == "style" ? slot.shapes : base.t == "shape" ? Design.shared.shape(base.v ?? "")?.shapes ?? [] : []
        let box = base.t == "style" ? slot.size : 24
        let parts = shapes.map { ($0, Drawings.path($0.d)) }
        let pictures = [base.t == "img" ? base.v : nil, ink].compactMap { $0.flatMap(Drawings.picture) }
        Canvas { context, size in
            let scale = min(size.width, size.height) / 24, inside = ["ring", "disc", "tile"].contains(style)
            var page = context
            page.translateBy(x: (size.width - scale * 24) / 2, y: (size.height - scale * 24) / 2)
            page.scaleBy(x: scale, y: scale)
            // the usual drawing in another weight, as customize.js does it
            func icon(_ to: GraphicsContext, _ ink: GraphicsContext.Shading = .foreground) {
                var to = to
                if inside { to.translateBy(x: 5.3, y: 5.3); to.scaleBy(x: 0.56, y: 0.56) }
                to.scaleBy(x: 24 / box, y: 24 / box)
                let solid = !parts.contains { !$0.0.fill }, unit = box / 24
                for (one, path) in parts {
                    var to = to
                    if let m = one.m { to.concatenate(CGAffineTransform(a: m[0], b: m[1], c: m[2], d: m[3], tx: m[4], ty: m[5])) }
                    let hollow = style == "outline" || style == "thin" && solid
                    let width = switch style { case "bold": solid || one.stroke > 0 ? 3.2 * unit : 0; case "thin": solid || one.stroke > 0 ? unit : 0; case "outline": 1.8 * unit; default: one.stroke }
                    if one.fill && !hollow { to.fill(path, with: ink, style: FillStyle(eoFill: one.even == true)) }
                    if width > 0 { let soft = solid && style != "default" || hollow; to.stroke(path, with: ink, style: StrokeStyle(lineWidth: width, lineCap: one.round || soft ? .round : .butt, lineJoin: one.joined || soft ? .round : .miter)) }
                }
            }
            switch style {
            case "ring": page.stroke(Path(ellipseIn: CGRect(x: 1.2, y: 1.2, width: 21.6, height: 21.6)), with: .foreground, lineWidth: 1.7); icon(page)
            case "disc", "tile":
                page.drawLayer { layer in
                    layer.fill(style == "disc" ? Path(ellipseIn: CGRect(x: 0, y: 0, width: 24, height: 24)) : Path(roundedRect: CGRect(x: 0, y: 0, width: 24, height: 24), cornerRadius: 6), with: .foreground)
                    layer.blendMode = .destinationOut
                    icon(layer, .color(.black))
                }
            default: icon(page)
            }
            for picture in pictures {
                let fit = 24 / max(picture.size.width, picture.size.height, 1), wide = picture.size.width * fit, high = picture.size.height * fit
                page.draw(Image(picture: picture), in: CGRect(x: 12 - wide / 2, y: 12 - high / 2, width: wide, height: high))
            }
        }
    }
}

/** Where the icons that can be changed are on screen, for the pencils. */
struct Spots: PreferenceKey {
    static let defaultValue: [(slot: String, box: Anchor<CGRect>)] = []
    static func reduce(value: inout [(slot: String, box: Anchor<CGRect>)], nextValue: () -> [(slot: String, box: Anchor<CGRect>)]) { value += nextValue() }
}

/** One of the site's own drawings, or what the listener or the theme put in its place. */
struct Icon: View {
    let name: String, size: CGFloat, slot: String?, off: Bool
    /** `slot` is the button as Customize knows it, where the drawing alone does not tell. `off` fades a picture, which can't change its colour. */
    init(_ name: String, _ size: CGFloat, slot: String? = nil, off: Bool = false) { self.name = name; self.size = size; self.slot = slot ?? Self.slots[name]; self.off = off }
    private static let slots = ["back_song": "previous", "next_song": "next", "play": "play", "pause": "pause", "shuffle": "shuffle", "loop": "loop", "lyrics": "lyrics", "queue": "queue", "more": "more", "settings": "settings", "pick": "switch",
        "eras": "eras", "search": "search", "library": "library", "recent": "history", "trophy": "leaderboard", "plus": "newplaylist", "info": "actInfo", "add_to_playlist": "actPlaylist", "link": "actLink", "scrobble": "actScrobble", "save": "actDownload",
        "open_out": "actExternal", "tracker": "actTracker", "play_next": "actNext", "to_queue": "actQueue", "delete": "actRemove", "close": "close", "back": "back", "clear": "clear", "forward": "arrow", "down": "dropdown"]
    var body: some View {
        if let slot {
            let conf = design.conf(slot), base = design.base(slot), picture = base.t == "img" || conf?.ink != nil
            Group {
                if design.filling(slot) { Color.clear }
                else if base == DesignBase("style", "default"), conf?.ink == nil { usual }
                else { Drawn(slot: Design.shared.slot(slot), base: base, ink: conf?.ink).opacity(picture && off ? 0.5 : 1) }
            }
            .frame(width: size, height: size).inked(design.ink(slot)).scaleEffect(conf?.size ?? 1).accessibilityHidden(true)
            .anchorPreference(key: Spots.self, value: .bounds) { design.pencils == nil ? [] : [(slot, $0)] }
        } else { usual.frame(width: size, height: size).accessibilityHidden(true) }
    }
    @ViewBuilder private var usual: some View {
        // drawn here, since a build without a Mac reuses the pictures of the last one that Apple's tools packed
        if name == "sound" { Canvas { context, size in
            context.scaleBy(x: size.width / 24, y: size.height / 24)
            context.stroke(Drawings.path("M6 4v16M12 4v16M18 4v16M3.8 9h4.4M9.8 15h4.4M15.8 7.5h4.4"), with: .foreground, style: StrokeStyle(lineWidth: 1.9, lineCap: .round))
        } } else { Image(name).resizable().renderingMode(.template).scaledToFit() }
    }
}
extension View {
    @ViewBuilder func inked(_ color: Color?) -> some View { if let color { foregroundStyle(color) } else { self } }
    /** The ground the listener chose for a button, or a picture that fills it. */
    func grounded<S: Shape>(_ slot: String?, _ usual: Color, in shape: S) -> some View {
        background {
            if let slot, design.filling(slot) { Drawn(slot: Design.shared.slot(slot), base: design.base(slot), ink: design.conf(slot)?.ink).clipShape(shape) }
            else { shape.fill(slot.flatMap(design.ground) ?? usual) }
        }
    }
}

/** The big round button. A theme can give it another form, or a ring that turns while a song plays, or make it a bell that rings. */
struct PlayFace: View {
    let size: CGFloat, drawing: CGFloat
    /** The button of the small player has no room to grow, and no ground unless a ring or bell gives it one. */
    var small = false
    @State private var turned = 0.0
    @State private var since: Date?
    @Environment(\.look) private var look
    @Environment(\.accessibilityReduceMotion) private var still
    var body: some View {
        let kind = design.state.look.shape, ring = Design.shared.rings[kind], bell = kind == "bell", bare = kind == "none" || small && ring == nil && !bell
        let slot = model.playing ? "pause" : "play"
        ZStack {
            if let ring {
                TimelineView(.animation(minimumInterval: 1 / 30, paused: !model.playing || still)) { frame in Cut(path: ring, hole: 6.3).rotationEffect(.degrees(turned + (since.map { frame.date.timeIntervalSince($0) } ?? 0) / 14 * 360)) }
                Cut(path: nil, hole: 0).padding(size * 0.275)
            } else if bell { Cut(path: Design.shared.bell, hole: 0) }
            else if !bare || design.ground(slot) != nil || design.filling(slot) { Color.clear.grounded(slot, look.text, in: form(kind)).shadow(color: .black.opacity(small ? 0 : 0.35), radius: 14, y: 10) }
            Group {
                if model.waiting { ProgressView().tint(bare ? look.text : look.bg).controlSize(size < 60 ? .small : .large) }
                else { Icon(slot, drawing).foregroundStyle(bare ? look.text : look.bg).offset(x: model.playing || small ? 0 : 2) }
            }.scaleEffect(ring != nil ? 0.58 : bell ? 0.8 : 1)
        }
        .frame(width: size, height: size)
        .scaleEffect(small ? 1 : ring != nil ? 1.3 : bell ? 1.22 : 1, anchor: bell ? UnitPoint(x: 0.5, y: 0.05) : .center)
        .keyframeAnimator(initialValue: 0.0, trigger: bell && !still && model.playing) { view, angle in view.rotationEffect(.degrees(angle), anchor: UnitPoint(x: 0.5, y: 0.05)) } keyframes: { _ in
            // it only rings when a song starts
            let on = bell && !still && model.playing ? 1.0 : 0
            CubicKeyframe(14 * on, duration: 0.135); CubicKeyframe(-11 * on, duration: 0.18); CubicKeyframe(7 * on, duration: 0.18); CubicKeyframe(-4 * on, duration: 0.18); CubicKeyframe(0, duration: 0.225)
        }
        .onChange(of: model.playing, initial: true) { _, on in
            if let since { turned = (turned + Date().timeIntervalSince(since) / 14 * 360).truncatingRemainder(dividingBy: 360) }
            since = on && !still ? .now : nil
        }
    }
    private func form(_ kind: String) -> UnevenRoundedRectangle {
        let (a, b) = switch kind { case "rounded": (0.3, 0.3); case "square": (0, 0); case "leaf": (0.5, 0.12); default: (0.5, 0.5) }
        return UnevenRoundedRectangle(topLeadingRadius: size * a, bottomLeadingRadius: size * b, bottomTrailingRadius: size * a, topTrailingRadius: size * b, style: .circular)
    }
}
/** A form cut from the text colour, or from metal with the Yeat theme. Without a path it is a disc. */
struct Cut: View {
    let path: String?, hole: CGFloat
    @Environment(\.look) private var look
    var body: some View {
        let outline = path.map(Drawings.path), metal = design.state.look.pack != nil ? Drawings.metal : nil
        ZStack { look.text; if let metal { metal.resizable() } }
            .mask {
                Canvas { context, size in
                    context.scaleBy(x: size.width / 24, y: size.height / 24)
                    if let outline { context.fill(outline, with: .color(.white), style: FillStyle(eoFill: true)) } else { context.fill(Path(ellipseIn: CGRect(x: 0, y: 0, width: 24, height: 24)), with: .color(.white)) }
                    if hole > 0 { context.blendMode = .destinationOut; context.fill(Path(ellipseIn: CGRect(x: 12 - hole, y: 12 - hole, width: hole * 2, height: hole * 2)), with: .color(.white)) }
                }
            }.accessibilityHidden(true)
    }
}
