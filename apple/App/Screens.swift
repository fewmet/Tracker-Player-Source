import Core
import SwiftUI

struct SectionTabs: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(\.look) private var look
    var body: some View {
        if let artist = model.artist, artist.tabs.count > 1 {
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach(artist.tabs) { tab in
                        let on = tab.key == model.section
                        Chip(text: tab.name, on: on) { if !on { model.open(artist, tab.key) } }
                    }
                }.padding(.horizontal, side)
            }.scrollIndicators(.never).fixedSize(horizontal: false, vertical: true)
        }
    }
}

struct PlayRow: View {
    var all = ""
    let play: () -> Void, shuffle: () -> Void
    var body: some View {
        HStack(spacing: 10) {
            Pill(text: "Play\(all)", icon: "play", strong: true, run: play).accessibilityIdentifier("play-all")
            Pill(text: "Shuffle\(all)", icon: "shuffle", run: shuffle).accessibilityIdentifier("shuffle-all")
        }
    }
}

struct ErasScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.shown) private var shown
    @State private var picking = false
    private var picked: Int { model.eras.count { model.pickedEras.contains($0.name) } }
    var body: some View {
        ZStack(alignment: .top) {
            grid.opacity(nav.era.isEmpty ? 1 : 0).allowsHitTesting(nav.era.isEmpty).accessibilityHidden(!nav.era.isEmpty) // stays where it was scrolled to
            if let name = nav.era.last { EraScreen(name: name).id(name) }
        }
    }
    private var grid: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                SheetTop(title: "Eras", sub: model.eras.isEmpty ? "" : "\(count(model.eras.count, "era")) · \(count(model.playableCount, "song"))") { nav.open = false }
                SectionTabs()
                if !model.eras.isEmpty {
                    Group {
                        if picking { PickBar(picked: picked, of: model.eras.count) { model.pickedEras = Set(model.eras.map(\.name)) } clear: { model.pickedEras = [] } cancel: { picking = false } }
                        else { HStack(spacing: 10) { PlayRow(all: " all") { model.playAll(nil, false) } shuffle: { model.playAll(nil, true) }; Pill(text: "Pick eras", icon: "") { picking = true }.accessibilityIdentifier("pick-eras") } }
                    }.padding(.horizontal, side).padding(.top, 12).padding(.bottom, 18)
                    LazyVGrid(columns: [desk ? GridItem(.adaptive(minimum: 170, maximum: .infinity), spacing: 20, alignment: .top) : GridItem(.adaptive(minimum: 150, maximum: 240), spacing: 15, alignment: .top)], spacing: desk ? 24 : 20) {
                        ForEach(model.eras) { era in
                            let on = picking && model.pickedEras.contains(era.name)
                            Button { if !picking { nav.era = [era.name] } else if on { model.pickedEras.remove(era.name) } else { model.pickedEras.insert(era.name) } } label: {
                                VStack(alignment: .leading, spacing: 1) {
                                    Cover(era: era.name, url: model.coverFor(era.name, era.songs[0]), moving: model.movingFor(era.name, nil), corner: 6, play: shown && nav.era.isEmpty).shadow(color: .black.opacity(0.42), radius: 10, y: 8).opacity(picking && !on ? 0.55 : 1)
                                        .overlay(alignment: .topTrailing) {
                                            if picking {
                                                RoundedRectangle(cornerRadius: 8).fill(on ? look.accent : .black.opacity(0.55)).strokeBorder(on ? look.accent : .white, lineWidth: 2).overlay { if on { Icon("check", 16).foregroundStyle(look.ink) } }.frame(width: 26, height: 26).padding(8)
                                            }
                                        }.padding(.bottom, 8)
                                    Text(era.name).font(.system(size: 14, weight: .medium)).tracking(-0.2).lineLimit(1)
                                    HStack(spacing: 0) {
                                        if era.year > 0 { Text(String(era.year)).fontWeight(.bold).foregroundStyle(look.accent); Text(" · ") }
                                        Text(era.countText)
                                    }.font(.system(size: 12.5)).foregroundStyle(look.soft58).lineLimit(1)
                                }
                            }.buttonStyle(Press()).accessibilityIdentifier("era").accessibilityAddTraits(on ? .isSelected : [])
                        }
                    }.padding(.horizontal, side)
                    if let credits = model.artist?.credits, !credits.isEmpty { Text("Maintained by: \(credits)").font(.system(size: 12.5)).foregroundStyle(look.dim).padding(side) }
                } else if let problem = model.problem { EmptyNote(text: problem, action: "Try again") { model.load() } }
                else if model.loading {
                    LazyVGrid(columns: [desk ? GridItem(.adaptive(minimum: 170, maximum: .infinity), spacing: 20) : GridItem(.adaptive(minimum: 150, maximum: 240), spacing: 15)], spacing: 64) { ForEach(0..<8, id: \.self) { _ in RoundedRectangle(cornerRadius: 6).fill(look.surface).aspectRatio(1, contentMode: .fit) } }.padding(side).accessibilityLabel("Loading")
                } else { EmptyNote(text: model.songs.isEmpty ? "Nothing here yet." : "Nothing here with what you chose to hide.") }
            }.padding(.bottom, 20)
        }.refreshable { await model.refresh() }.accessibilityIdentifier("eras")
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if picking {
                GoBtn(text: picked == 0 ? "Shuffle" : "Shuffle \(count(picked, "era"))") { picking = false; model.shufflePicked() }.accessibilityIdentifier("shuffle-picked")
                    .disabled(!model.visible.contains { model.pickedEras.contains($0.era) && model.rules.playable($0) }).frame(maxWidth: desk ? 560 : .infinity).padding(.horizontal, side).padding(.vertical, 14)
            }
        }
        .onChange(of: nav.open) { picking = false }.onChange(of: model.artist?.key) { picking = false }
    }
}
extension View {
    @ViewBuilder func noBar() -> some View {
        #if os(iOS)
        toolbar(.hidden, for: .navigationBar)
        #else
        self
        #endif
    }
    @ViewBuilder func bar(_ title: String, _ color: Color) -> some View {
        #if os(iOS)
        navigationTitle(title).navigationBarTitleDisplayMode(.inline).toolbarBackground(color, for: .navigationBar).toolbarBackground(.visible, for: .navigationBar)
        #else
        navigationTitle(title)
        #endif
    }
}

private struct EraScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let name: String
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.shown) private var shown
    var body: some View {
        Group {
            if let era = model.eras.first(where: { $0.name == name }) {
                let playable = era.songs.count(where: model.rules.playable), songs = model.eraSort.sorted(era.songs)
                List {
                    VStack(alignment: .leading, spacing: 0) {
                        SheetTop(title: era.name, sub: model.artist?.tabs.first { $0.key == model.section }?.name ?? "", back: ("Eras", { nav.era = [] })) { nav.open = false }.padding(.horizontal, -side)
                        HStack(spacing: 18) {
                            Cover(era: era.name, url: model.coverFor(era.name, era.songs[0]), size: desk ? 190 : 136, moving: model.movingFor(era.name, nil), corner: 8, play: shown).shadow(color: .black.opacity(0.55), radius: 22, y: 18)
                            VStack(alignment: .leading, spacing: 12) {
                                VStack(alignment: .leading, spacing: 3) {
                                    HStack(spacing: 0) {
                                        if era.year > 0 { Text(String(era.year)).fontWeight(.bold).foregroundStyle(look.accent); Text(" · ") }
                                        Text(era.countText)
                                    }
                                    if era.more > 0 { Text("\(era.more) more from this era") }
                                    if playable < era.songs.count { Text("\(playable) playable") }
                                }.font(.system(size: 13, weight: .medium)).foregroundStyle(look.soft58)
                                PlayRow { model.playAll(era.name, false) } shuffle: { model.playAll(era.name, true) }.disabled(playable == 0)
                            }
                        }
                        if songs.count > 1 {
                            Menu { Picker("Sort songs", selection: Binding { model.eraSort } set: { model.sortEra($0) }) { ForEach(EraSort.allCases, id: \.self) { Text($0.label).tag($0) } }.pickerStyle(.inline).labelsHidden() } label: {
                                HStack(spacing: 8) { Text(model.eraSort.label).lineLimit(1); Icon("down", 12).foregroundStyle(look.dim) }
                                    .font(.system(size: 12.5, weight: .semibold)).foregroundStyle(look.text).padding(.horizontal, 13).frame(height: 33).background(look.surface, in: .capsule).overlay(Capsule().strokeBorder(look.hair))
                            }.menuStyle(.button).buttonStyle(.plain).accessibilityIdentifier("sort").padding(.top, 10)
                        }
                    }.padding(.horizontal, side).padding(.bottom, 12).flat()
                    ForEach(Array(songs.enumerated()), id: \.offset) { i, song in
                        VStack(alignment: .leading, spacing: 0) {
                            if model.eraSort == .tracker, era.more > 0, i > 0, !song.onAlbum, songs[i - 1].onAlbum { Text("Also from this era").font(.system(size: 16, weight: .bold)).padding(.horizontal, side).padding(.top, 20).padding(.bottom, 8) }
                            SongRow(song: song, number: i + 1) { model.play(song, inEra: era.name) }
                        }.flat()
                    }
                }.plainList().accessibilityIdentifier("songs")
            } else if model.loading { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
            else { EmptyNote(text: "This era isn't in \(model.artist?.name ?? "this tracker") right now.", action: "All eras") { nav.era = [] } }
        }.background(desk ? .clear : look.sheet)
    }
}

func copy(_ text: String) {
    #if os(macOS)
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
    #else
    UIPasteboard.general.string = text
    #endif
}
struct SongMenu: View {
    let song: Song
    var playlist: Playlist?
    var tint: Color?
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        Button { nav.sheet = .menu(song, playlist) } label: { Icon("more", 18).foregroundStyle(tint ?? look.soft58).frame(width: 44, height: 44).contentShape(.rect) }
            .buttonStyle(Press()).accessibilityLabel("More for \(songHeading(song, model.titles))")
    }
}

/** One song. Everything the tracker says about it fits on three lines. */
struct SongRow: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let song: Song
    var number: Int?
    var cover = false, showEra = false
    var playlist: Playlist?
    var start: AnyView?
    var end: AnyView?
    let play: () -> Void
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    var body: some View {
        let now = model.current == song, playable = model.rules.playable(song), opens = song.streamingOnly && song.originalLink.hasPrefix("http")
        let (title, credits) = listTitle(song, model.titles)
        HStack(spacing: 0) {
            if let start { start }
            Button {
                if playable { play() } else if opens, let url = URL(string: song.originalLink) { openURL(url) }
                else { model.say("\(songHeading(song, model.titles)) is marked \(song.unavailable.isEmpty ? "hidden" : song.unavailable): there is no audio to play.") }
            } label: {
                HStack(spacing: 12) {
                    if cover { Cover(era: song.era, url: model.coverFor(song.era, song), size: 46, corner: 6) }
                    else if let number { Text("\(number)").font(.system(size: 14, weight: .medium).monospacedDigit()).foregroundStyle(now ? look.accent : look.dim).frame(width: 24, alignment: .leading).padding(.trailing, -2) }
                    VStack(alignment: .leading, spacing: 3) {
                        Text(credits.isEmpty ? title : "\(title) \(credits)").font(.system(size: 15, weight: .medium)).tracking(-0.2).foregroundStyle(now ? look.accent : look.text).lineLimit(1)
                        SongFacts(song: song, showEra: showEra)
                    }.opacity(playable || opens ? 1 : 0.55)
                    Spacer(minLength: 0)
                }.padding(.vertical, desk ? 7 : 8.5)
            }.buttonStyle(Press()).accessibilityIdentifier("song")
            if !playable, !opens, !song.unavailable.isEmpty { Text(song.unavailable.uppercased()).font(.system(size: 10, weight: .heavy)).tracking(0.6).foregroundStyle(look.dim).lineLimit(1).fixedSize().padding(.horizontal, 8).padding(.vertical, 3).overlay { Capsule().strokeBorder(look.hair, lineWidth: 1) } }
            if let end { end } else { SongMenu(song: song, playlist: playlist) }
        }
        .padding(.leading, desk ? 10 : side).padding(.trailing, desk ? 5 : side - 5).hoverGround().padding(.horizontal, desk ? side - 10 : 0).overlay(alignment: .bottom) { if !desk { Rectangle().fill(.white.opacity(0.05)).frame(height: 1).padding(.horizontal, side) } }
    }
}

struct SongFacts: View {
    let song: Song
    var showEra = false, lines = 1
    @Environment(\.look) private var look
    var body: some View {
        let tag = song.portion, from = !song.artist.isEmpty && song.artist != model.artist?.key ? song.artistName : ""
        let dot = part(" · ", look.dim)
        // the file's own length for the song that is on, like the site
        let length = model.seconds > 0 && model.current?.key == song.key ? clock(model.seconds) : song.length.isEmpty ? "?:??" : song.length
        var line = AttributedString()
        for (n, text) in [showEra ? song.era : "", length, song.quality].filter({ !$0.isEmpty }).enumerated() { if n > 0 { line += dot }; line += part(text, look.soft58) }
        if !song.date.isEmpty { line += dot; var date = part(song.date, look.accent); date.font = .system(size: 12.5, weight: .semibold); line += date }
        return HStack(spacing: 7) {
            if !from.isEmpty { Text(part(from, look.soft58) + part(" ·", look.dim)).font(.system(size: 12.5)).lineLimit(1) }
            if !tag.isEmpty {
                let color = tagColor(tag) ?? look.soft58
                Text(tag.uppercased()).font(.system(size: 10.5, weight: .heavy)).tracking(0.3).foregroundStyle(color).padding(.horizontal, 6).frame(height: 16).background(color.opacity(0.16), in: .rect(cornerRadius: 5)).fixedSize()
            }
            if model.downloads.has(song) { Icon("get_app", 13).foregroundStyle(look.accent).accessibilityLabel("Downloaded") }
            Text(line).font(.system(size: 12.5)).lineLimit(lines)
        }.frame(height: lines == 1 ? 17 : nil)
    }
    private func part(_ text: String, _ color: Color) -> AttributedString { var one = AttributedString(text); one.foregroundColor = color; return one }
}
