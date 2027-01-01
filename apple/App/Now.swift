import Core
import SwiftUI

struct SeekBar: View {
    /** The thin one of the player bar, with the times at its ends. */
    var slim = false
    @State private var over = false
    /** Lets go by itself, also when another gesture takes the finger over: the bar would stay where it was held. */
    @GestureState private var held: Double?
    @Environment(\.look) private var look
    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.25)) { _ in
            let end = max(model.seconds, 1), at = held ?? min(model.position, end)
            let left = model.seconds > 0 ? "-" + clock(max(model.seconds - at, 0)) : "0:00", thick: CGFloat = slim ? 4 : 6
            HStack(spacing: 10) {
                if slim { Text(clock(at)).frame(minWidth: 36, alignment: .trailing).accessibilityIdentifier("position") }
                VStack(spacing: 0) {
                GeometryReader { box in
                    ZStack(alignment: .leading) {
                        Capsule().fill(.white.opacity(0.16)).frame(height: thick)
                        Capsule().fill(look.accent).frame(width: box.size.width * at / end, height: thick)
                        let own = design.conf("knob") != nil || design.base("knob") != DesignBase("style", "default"), wide: CGFloat = own ? 24 : slim ? 11 : held == nil ? 12 : 18
                        Group { if own { Icon("knob", 24, slot: "knob").foregroundStyle(look.text) } else { Circle().fill(.white).shadow(color: .black.opacity(0.5), radius: 2, y: 1).anchorPreference(key: Spots.self, value: .bounds) { design.pencils == nil ? [] : [("knob", $0)] } } }
                            .frame(width: wide, height: wide).offset(x: box.size.width * at / end - wide / 2).opacity(!slim || own || over || held != nil ? 1 : 0)
                    }.frame(maxHeight: .infinity).contentShape(.rect)
                        .gesture(DragGesture(minimumDistance: 0).updating($held) { drag, held, _ in held = min(max(drag.location.x / box.size.width, 0), 1) * end }.onEnded { model.seek(min(max($0.location.x / box.size.width, 0), 1) * end) })
                }.frame(height: slim ? 15 : 26).onHover { over = $0 }
                if !slim { HStack { Text(clock(at)).accessibilityIdentifier("position"); Spacer(); Text(left) } }
                }
                if slim { Text(left).frame(minWidth: 36, alignment: .leading) }
            }.font(.system(size: slim ? 11 : 11.5, weight: .semibold).monospacedDigit()).tracking(0.2).foregroundStyle(look.dim)
            .accessibilityElement(children: .ignore).accessibilityLabel("Position in the song").accessibilityValue(clock(at)).accessibilityIdentifier("seek")
            .accessibilityAdjustableAction { model.seek(model.position + ($0 == .increment ? 10 : -10)) }
        }
    }
}

struct PlayerScreen: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let song = model.current
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Button { nav.sheet = .artists } label: {
                    HStack(spacing: 6) {
                        Cover(era: model.artist?.name ?? "", url: model.photos[model.artist?.key ?? ""] ?? "", size: 18, corner: 9).id(model.artist?.key)
                        Text(model.artist?.name ?? "Tracker Player").font(.system(size: 14, weight: .bold)).tracking(-0.2).lineLimit(1)
                        Icon("pick", 11).foregroundStyle(look.soft58)
                    }.padding(.horizontal, 12).padding(.leading, -3).frame(height: 34).background(look.surface, in: .capsule).overlay { Capsule().strokeBorder(look.hair, lineWidth: 1) }.padding(.vertical, 5).contentShape(.rect)
                }.buttonStyle(Press()).transformAnchorPreference(key: Spots.self, value: .bounds) { spots, box in spots = spots.map { ($0.slot, box) } }.padding(.vertical, -5).fixedSize().accessibilityHint("Choose a tracker").accessibilityIdentifier("artist")
                Text(model.playingFrom.uppercased()).font(.system(size: 11, weight: .bold)).tracking(0.8).foregroundStyle(look.soft58).lineLimit(1).frame(maxWidth: .infinity)
                RoundBtn(icon: "settings", label: "Settings", ground: look.surface) { nav.settings = true }
            }.padding(.top, 16)
            GeometryReader { box in
                let side = max(min(box.size.width, box.size.height, 620), 60), shown = song != nil && model.playing ? side : side * 0.88
                let corner = design.state.look.corners == 12 ? 12 : side * design.state.look.corners / 100
                Group {
                    if let song { Cover(era: song.era, url: model.coverFor(song.era, song), size: side, moving: model.movingFor(song.era, song.artist), corner: corner, play: !nav.covered).id(song.key) }
                    else { RoundedRectangle(cornerRadius: corner).fill(.white.opacity(0.06)).overlay { Text("No Cover Art").font(.system(size: 13, weight: .semibold)).foregroundStyle(look.dim) }.frame(width: side, height: side) }
                }
                .scaleEffect(shown / side).shadow(color: .black.opacity(0.6), radius: 34, y: 28).animation(.easeOut(duration: 0.4), value: shown)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }.padding(.vertical, 14)
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(song.map { songHeading($0, model.titles) } ?? "Nothing playing").font(.system(size: 21, weight: .bold)).tracking(-0.5).lineLimit(2).accessibilityIdentifier("title")
                    if let song { Button { nav.show(song) } label: { Text(song.era).font(.system(size: 17, weight: .medium)).tracking(-0.3).foregroundStyle(look.accent).lineLimit(1).padding(.vertical, 11).contentShape(.rect) }.buttonStyle(Press()).padding(.vertical, -11).accessibilityHint("Opens this era") }
                }.frame(maxWidth: .infinity, alignment: .leading)
                RoundBtn(icon: "more", label: "More options", ground: look.surfaceHigh) { if let song { nav.sheet = .menu(song, nil) } }.disabled(song == nil)
            }
            Group { if let song { SongFacts(song: song) } else { Color.clear } }.frame(maxWidth: .infinity, alignment: .leading).frame(height: 17).padding(.top, 11)
            SeekBar().padding(.top, 8)
            HStack(spacing: 34) {
                transport("back_song", "Previous song") { model.previous() }
                Button { model.playPause() } label: {
                    PlayFace(size: 72, drawing: 32)
                }.buttonStyle(Press()).accessibilityLabel(model.playing ? "Pause" : "Play").accessibilityIdentifier("play")
                transport("next_song", "Next song") { model.next() }
            }.padding(.top, 6)
            HStack {
                extra("lyrics", "Lyrics", nil) { nav.lyrics = true }.accessibilityIdentifier("lyrics")
                Spacer()
                extra("shuffle", model.shuffle ? "Shuffle is on" : "Shuffle is off", model.shuffle) { model.toggleShuffle() }
                Spacer()
                extra("loop", model.looping ? "Loop is on" : "Loop is off", model.looping) { model.toggleLoop() }.accessibilityIdentifier("loop")
                Spacer()
                extra("queue", "Up next", nil) { nav.queue = true }
            }.padding(.horizontal, -8).padding(.top, 16).padding(.bottom, 18)
        }.padding(.horizontal, 24).frame(maxWidth: 520).frame(maxWidth: .infinity)
    }
    private func transport(_ icon: String, _ label: String, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { Icon(icon, 32).frame(width: 56, height: 56).grounded(icon == "back_song" ? "previous" : "next", .clear, in: .circle) }.buttonStyle(Press()).accessibilityLabel(label)
    }
    /** `on` puts the site's small dot under an icon that is switched on. */
    private func extra(_ icon: String, _ label: String, _ on: Bool?, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { Icon(icon, 22, off: on == false).foregroundStyle(on == true ? look.accent : look.soft58).frame(width: 44, height: 44).grounded(icon, .clear, in: .circle).overlay(alignment: .bottom) { if on == true { Circle().fill(look.accent).frame(width: 4, height: 4) } } }.buttonStyle(Press()).accessibilityLabel(label).accessibilityAddTraits(on == true ? .isSelected : [])
    }
}

struct LyricsScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    var body: some View {
        let lyrics = model.lyrics, style = model.lyricsLook
        let size: CGFloat = style.size == "small" ? 21 : style.size == "large" ? (desk ? 42 : 30) : desk ? 30 : 24
        if let song = model.current {
            let (title, producers) = splitHeading(song, model.titles)
            GeometryReader { page in
            // on a wide page the cover stands beside the words, on a phone above them
            let across = page.size.width + 236, cover = min(max(200, across * 0.3), 520), art = min(cover, page.size.height + 88 - 330)
            (desk && style.cover ? AnyLayout(HStackLayout(alignment: .top, spacing: min(max(28, across * 0.04), 72))) : AnyLayout(VStackLayout(spacing: 0))) {
                if style.cover, desk {
                    VStack(alignment: .leading, spacing: 22) {
                        Cover(era: song.era, url: model.coverFor(song.era, song), size: art, moving: model.movingFor(song.era, song.artist), corner: 10).id(song.key)
                        VStack(alignment: .leading, spacing: 6) {
                            Text(title).font(.system(size: min(max(22, across * 0.02), 34), weight: .heavy)).fixedSize(horizontal: false, vertical: true)
                            Text([producers, model.artistOf(song), song.era].filter { !$0.isEmpty }.joined(separator: "\n")).font(.system(size: 17)).lineSpacing(2).foregroundStyle(look.soft58)
                        }
                    }.frame(width: cover, alignment: .leading).frame(maxHeight: .infinity).padding(.leading, side)
                } else if style.cover {
                    HStack(alignment: .top, spacing: 16) {
                        Cover(era: song.era, url: model.coverFor(song.era, song), size: 112, moving: model.movingFor(song.era, song.artist), corner: 10).id(song.key)
                        VStack(alignment: .leading, spacing: 5) {
                            Text(title).font(.system(size: 20, weight: .heavy)).fixedSize(horizontal: false, vertical: true)
                            Text([producers, model.artistOf(song), song.era].filter { !$0.isEmpty }.joined(separator: "\n")).font(.system(size: 15)).lineSpacing(2).foregroundStyle(look.soft58).fixedSize(horizontal: false, vertical: true)
                        }.frame(maxWidth: .infinity, minHeight: 112, alignment: .leading)
                        close
                    }.padding(.horizontal, side).padding(.bottom, 14)
                } else { SheetTop(title: "Lyrics") { nav.lyrics = false } }
                VStack(spacing: 0) {
                if let timed = lyrics.timed {
                    TimedWords(rows: timed.rows, version: lyrics.version, size: size).id(lyrics.turn)
                    if !lyrics.credit.isEmpty { Text(lyrics.credit).font(.small).foregroundStyle(look.muted) }
                    HStack(spacing: 4) {
                        Button("Earlier") { lyrics.nudge(-0.5) }.frame(minWidth: 80, minHeight: 44)
                        Text(lyrics.shift == 0 ? "In time" : "\(lyrics.shift > 0 ? "+" : "")\(String(lyrics.shift)) s").font(.small).foregroundStyle(look.muted)
                        Button("Later") { lyrics.nudge(0.5) }.frame(minWidth: 80, minHeight: 44)
                    }.buttonStyle(.plain).fontWeight(.medium)
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 16) {
                            if !lyrics.note.isEmpty { Text(lyrics.note).foregroundStyle(look.muted) }
                            if !lyrics.credit.isEmpty { Text(lyrics.credit).foregroundStyle(look.muted) }
                            if let link = lyrics.link { MainButton(text: "Open on Genius", icon: "arrow.up.right.square", quiet: true) { if let url = URL(string: link) { openURL(url) } }.fixedSize() }
                            if lyrics.canRetry { MainButton(text: "Try again", quiet: true) { lyrics.retry() }.fixedSize() }
                            if !lyrics.plain.isEmpty { Text(lyrics.plain).font(.system(size: size * 0.74)).lineSpacing(size * 0.3).textSelection(.enabled) }
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 20).padding(.horizontal, desk ? (style.cover ? 0 : side) : 20)
                    }
                }
                }.padding(.trailing, desk && style.cover ? side : 0)
            }
            }
            .onAppear { lyrics.setOpen(true); awake(true) }.onDisappear { lyrics.setOpen(false); awake(false) }
        } else if desk { VStack(spacing: 0) { SheetTop(title: "Lyrics") {}; EmptyNote(text: "Play a song to see its lyrics."); Spacer() } }
    }
    private var close: some View { RoundBtn(icon: "close", label: "Close", size: 32, drawing: 15, tint: look.soft58, ground: look.surfaceHigh) { nav.lyrics = false }.keyboardShortcut(.cancelAction) }
    private func awake(_ on: Bool) {
        #if os(iOS)
        UIApplication.shared.isIdleTimerDisabled = on
        #endif
    }
}

private struct Spark { let x, y, size, vx, vy: CGFloat, born: Double }
/** Where the light on the words is now, for the sparks to fall from. */
private final class Tip: @unchecked Sendable { var line = -1, row = CGRect.zero, spot: CGPoint?, sparks: [Spark] = [] }

/** The words light up letter by letter on the song's own clock; the line being sung stays in the middle. */
private struct TimedWords: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let rows: [LyricRow], version: Int, size: CGFloat
    @State private var current = -1
    /** The line in the middle: the page sets off a moment before the line does, so it is in place when it starts. */
    @State private var shown = -1
    /** The line being sung is over and the next one is far off. */
    @State private var rests = false
    /** Off until the page has gone to the line being sung: it goes there at once, not past every line before it. */
    @State private var gliding = false
    @State private var touched = Date.distantPast
    @State private var tip = Tip()
    @Environment(\.look) private var look
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        let style = model.lyricsLook, edge: CGFloat = desk ? (style.cover ? 0 : side) : 20
        GeometryReader { box in
            ScrollViewReader { page in
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(rows.indices, id: \.self) { i in
                            Button { touched = .distantPast; model.lyrics.skip(to: rows[i]) } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    if !rows[i].main.isEmpty { words(rows[i], i, shimmer: style.shimmer && !still) }
                                    if !rows[i].adlibs.isEmpty { adlibs(rows[i], i) }
                                }
                                .padding(.trailing, max(0, box.size.width - 2 * edge) * 0.08) // room for the line being sung to grow
                                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                                .scaleEffect(i == current && !rests ? Light.grown : 1, anchor: .leading)
                                .animation(still ? nil : .timingCurve(0.2, 0.8, 0.2, 1, duration: 0.5), value: i == current && !rests)
                            }.buttonStyle(Press()).id(i).accessibilityAddTraits(i == current ? .isSelected : []).accessibilityHint("Skips to this line")
                        }
                    }.padding(.horizontal, edge).padding(.top, 12).padding(.bottom, box.size.height / 2)
                }
                .accessibilityIdentifier("words")
                .onScrollPhaseChange { _, phase in if phase == .interacting || phase == .tracking { touched = .now } }
                .onChange(of: version) { // better times for the same song: the lines moved, the singer did not
                    if Date().timeIntervalSince(touched) >= 4 { page.scrollTo(max(lyricLineAt(rows, model.lyrics.time), 0), anchor: .center) }
                }
                .onChange(of: shown) {
                    if Date().timeIntervalSince(touched) < 4 { return } // someone reading ahead is left alone
                    if still || !gliding { page.scrollTo(shown, anchor: .center) } else { withAnimation(.timingCurve(0.33, 1, 0.68, 1, duration: 0.6)) { page.scrollTo(shown, anchor: .center) } }
                }
            }
            .overlay { if style.sparks, !still { Sparks(tip: tip) } }
        }
        .coordinateSpace(.named("words"))
        .clipped()
        .task(id: version) {
            gliding = false
            let from = Date.now
            while !Task.isCancelled {
                let time = model.lyrics.time, now = lyricLineAt(rows, time), ahead = max(lyricLineAt(rows, time + 0.3), 0), over = lyricRests(rows, now, time)
                if now != current { tip.spot = nil; tip.line = now; current = now }
                if over != rests { rests = over }
                if ahead != shown { shown = ahead }
                if !gliding, Date.now.timeIntervalSince(from) > 0.3 { gliding = true }
                try? await Task.sleep(for: .milliseconds(30))
            }
        }
    }

    @ViewBuilder private func words(_ row: LyricRow, _ i: Int, shimmer: Bool) -> some View {
        let text = Text(row.main).font(.system(size: size, weight: .bold)).multilineTextAlignment(.leading)
        let lit = i == current && !rests, near = lit || i == current + 1
        ZStack(alignment: .topLeading) {
            text.foregroundStyle(near ? look.muted : look.dim).animation(still ? nil : .easeOut(duration: 0.5), value: near)
            // the light is there at once and fades when the line is over
            if lit { TimelineView(.animation(minimumInterval: 1 / 60, paused: !model.playing)) { frame in
                text.foregroundStyle(look.text).textRenderer(Light(letters: lyricLetters(row, model.lyrics.time), of: row.main.utf16.count, bright: look.accent, glint: shimmer ? look.text : nil, phase: frame.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.6) / 1.6, line: i, tip: tip))
            }.onGeometryChange(for: CGRect.self) { $0.frame(in: .named("words")) } action: { if tip.line == i { tip.row = $0 } }
            .accessibilityHidden(true).transition(.asymmetric(insertion: .identity, removal: .opacity)) }
        }.animation(still ? nil : .easeOut(duration: 0.5), value: lit)
    }
    @ViewBuilder private func adlibs(_ row: LyricRow, _ i: Int) -> some View {
        if i == current, !rests { TimelineView(.periodic(from: .now, by: 0.05)) { _ in adlibText(row, until: model.lyrics.time) } } else { adlibText(row, until: i < current ? .infinity : -.infinity) }
    }
    private func adlibText(_ row: LyricRow, until time: Double) -> some View {
        var line = AttributedString()
        for (n, adlib) in row.adlibs.enumerated() {
            var part = AttributedString((n > 0 ? " " : "") + adlib.text)
            part.foregroundColor = adlib.t <= time && time.isFinite ? look.accent : look.dim
            line += part
        }
        return Text(line).font(.system(size: size * 0.66, weight: .medium)).multilineTextAlignment(.leading)
    }
}

private struct Light: TextRenderer {
    let letters: Double, of: Int, bright: Color, glint: Color?, phase: Double, line: Int, tip: Tip
    /** How much larger the line being sung is. */
    static let grown: CGFloat = 1.08
    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        let glyphs = layout.flatMap { line in line.flatMap { $0 } }
        guard let zero = glyphs.first?.characterIndices.first else { return }
        let whole = layout.reduce(CGRect.null) { $0.union($1.typographicBounds.rect) }
        var spot: CGPoint?
        for line in layout {
            // how far the light has come on this line
            var x = line.typographicBounds.rect.minX
            for run in line { for glyph in run {
                let from = Double(glyph.characterIndices.first.map { zero.distance(to: $0) } ?? 0), long = Double(max(glyph.characterIndices.count, 1)), box = glyph.typographicBounds.rect
                let part = min(max((letters - from) / long, 0), 1)
                if part > 0 { x = max(x, box.minX + box.width * part) }
                if part > 0, part < 1 { spot = CGPoint(x: x, y: line.typographicBounds.rect.minY + 5) }
            } }
            let area = line.typographicBounds.rect.insetBy(dx: 0, dy: -4)
            if x <= area.minX { continue }
            context.drawLayer { lit in
                lit.clip(to: Path(CGRect(x: area.minX - 4, y: area.minY, width: x - area.minX + 4, height: area.height)))
                lit.draw(line)
                lit.blendMode = .sourceAtop
                let wide = whole.width / 2, slide = whole.minX - wide + phase * (whole.width + wide * 2)
                lit.fill(Path(area.insetBy(dx: -8, dy: -8)), with: glint.map { .linearGradient(Gradient(colors: [bright, $0, bright]), startPoint: CGPoint(x: slide - wide / 2, y: 0), endPoint: CGPoint(x: slide + wide / 2, y: wide / 4)) } ?? .color(bright))
            }
        }
        if tip.line == self.line { tip.spot = letters > 0 && letters < Double(of) ? spot : nil }
    }
}

private struct Sparks: View {
    let tip: Tip
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 60, paused: !model.playing)) { frame in
            Canvas { context, page in
                let now = frame.date.timeIntervalSinceReferenceDate
                if let spot = tip.spot, now - (tip.sparks.last?.born ?? 0) > 0.05 {
                    tip.sparks.append(Spark(x: tip.row.minX + spot.x * Light.grown, y: tip.row.minY + spot.y * Light.grown, size: .random(in: 0.9...1.8), vx: .random(in: -36...24), vy: .random(in: -100 ... -50), born: now))
                }
                tip.sparks.removeAll { spark in
                    let age = now - spark.born, y = spark.y + spark.vy * age + 260 * age * age
                    if y <= page.height {
                        context.fill(Path(ellipseIn: CGRect(x: spark.x + spark.vx * age - spark.size, y: y - spark.size, width: spark.size * 2, height: spark.size * 2)), with: .color(.white.opacity(0.85 + 0.15 * sin(now * 33 + spark.born))))
                    }
                    return y > page.height
                }
            }
        }.allowsHitTesting(false).accessibilityHidden(true)
    }
}

struct QueueScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        VStack(spacing: 0) {
            SheetTop(title: "Up next") { nav.queue = false }
            List {
                if let song = model.current {
                    head("Now playing") {}.padding(.top, 4).flat()
                    SongRow(song: song, cover: true, showEra: true, end: AnyView(EmptyView())) {}.flat()
                }
                if model.upNext.isEmpty { EmptyNote(text: "Nothing up next.").flat() }
                ForEach(Array(model.upNext.enumerated()), id: \.element.id) { i, item in
                    VStack(spacing: 0) {
                        if i == 0 || model.upNext[i - 1].origin != item.origin { title(item.origin).padding(.top, 16).padding(.bottom, 6) }
                        SongRow(song: item.song, cover: true, showEra: true, start: AnyView(Icon("drag", 16).foregroundStyle(look.muted).frame(width: 24, height: 44).padding(.trailing, 10).accessibilityHidden(true)), end: AnyView(HStack(spacing: 6) {
                            if i > 0 { RoundBtn(icon: "play_next", label: "Play next", drawing: 18, tint: look.muted) { model.playNext(item.song) } }
                            RoundBtn(icon: "remove", label: "Remove from the queue", drawing: 15, tint: look.soft58) { model.removeAt(i) }
                        })) { model.playAt(i) }
                    }.flat()
                    .accessibilityAction(named: "Move up") { model.moveInQueue(i, i - 1) }.accessibilityAction(named: "Move down") { model.moveInQueue(i, i + 1) }
                }.onMove { from, to in if let from = from.first { model.moveInQueue(from, to > from ? to - 1 : to) } }
            }.plainList().accessibilityIdentifier("queue")
        }
    }
    @ViewBuilder private func title(_ origin: PlayQueue.Origin) -> some View {
        switch origin {
        case .manual: head("Next in queue") { LinkBtn(text: "Clear") { model.clearManual() } }
        case .playlist: head("Next from \(model.source)") { note(model.shuffle ? "Shuffled" : "In order") }
        case .auto: head("Autoplay") { note(!model.shuffle ? "Next in order" : model.mixing.isEmpty ? "Shuffled from \(model.source)" : "Shuffled from your mix") }
        }
    }
    private func note(_ text: String) -> some View { Text(text).font(.system(size: 11, weight: .semibold)).foregroundStyle(look.dim).lineLimit(1) }
    private func head(_ text: String, @ViewBuilder _ end: () -> some View) -> some View {
        HStack(spacing: 16) { Text(text.uppercased()).font(.system(size: 12, weight: .heavy)).tracking(0.9).foregroundStyle(look.soft58).lineLimit(1).accessibilityLabel(text); Spacer(minLength: 0); end() }.padding(.horizontal, side)
    }
}
extension View {
    /** A row without the system's own margins and lines. */
    func flat() -> some View {
        #if os(macOS)
        let own = EdgeInsets(top: 0, leading: -8, bottom: 0, trailing: -8) // the Mac's lists keep 8 at each side for themselves
        #else
        let own = EdgeInsets()
        #endif
        return listRowInsets(own).listRowSeparator(.hidden).listRowBackground(Color.clear)
    }
    func plainList() -> some View { listStyle(.plain).scrollContentBackground(.hidden).environment(\.defaultMinListRowHeight, 0) }
}
