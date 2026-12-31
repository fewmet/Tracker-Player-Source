import Core
import SwiftUI

// The sheets behind the tabs, other than the eras. Sizes are the site's (site-look/look.txt).

/** The site's field for searching. */
struct SearchField: View {
    let hint: String
    @Binding var text: String
    @Environment(\.desk) private var desk
    @Environment(\.shown) private var shown
    @FocusState private var typing: Bool
    @Environment(\.look) private var look
    var body: some View {
        HStack(spacing: 9) {
            Icon("search", 16, slot: "searchField").foregroundStyle(look.dim)
            TextField("", text: $text, prompt: Text(hint).foregroundStyle(look.dim)).textFieldStyle(.plain).font(.system(size: 16)).autocorrectionDisabled().focused($typing).submitLabel(.search).accessibilityLabel(hint)
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
            if !text.isEmpty { RoundBtn(icon: "clear", label: "Clear search", size: 30, drawing: 18, tint: look.dim) { text = "" } }
        }
        .padding(.leading, 13).padding(.trailing, 6).frame(height: 42).background(.white.opacity(0.1), in: .rect(cornerRadius: 12))
        .overlay { if typing { RoundedRectangle(cornerRadius: 12).inset(by: -2).strokeBorder(look.soft, lineWidth: 2) } }
        .contentShape(.rect).onTapGesture { typing = true }
        .onChange(of: shown, initial: true) { typing = shown && desk } // a wide window has a keyboard, so typing starts at once
    }
}

struct SearchScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @State private var query = ""
    @State private var era = "all"
    @State private var found: [Song]?
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        VStack(spacing: 0) {
            SheetTop(title: "Search") { nav.open = false }
            SearchField(hint: "Songs, eras, producers", text: $query).upTo(520).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, side).accessibilityIdentifier("search")
            HStack(spacing: 8) {
                SectionTabs()
                if model.eras.count > 1 {
                    Menu { Picker("Era", selection: $era) { Text("All eras").tag("all"); ForEach(model.eras) { Text($0.name).tag($0.name) } }.pickerStyle(.inline).labelsHidden() } label: {
                        HStack { Text(era == "all" ? "All eras" : era).lineLimit(1); Spacer(minLength: 4); Icon("down", 12).foregroundStyle(look.dim) }
                            .font(.system(size: 12.5, weight: .semibold)).foregroundStyle(look.text).padding(.horizontal, 13).frame(width: desk ? 242 : 175, height: 33).background(look.surface, in: .capsule).overlay { Capsule().strokeBorder(look.hair, lineWidth: 1) }
                    }.menuStyle(.button).buttonStyle(.plain).padding(.trailing, side).accessibilityLabel("Era")
                }
            }.padding(.vertical, 8)
            if let found, !found.isEmpty {
                List {
                    ForEach(Array(found.prefix(250).enumerated()), id: \.offset) { _, song in SongRow(song: song, cover: true, showEra: true) { model.play(song) }.flat() }
                    if found.count > 250 { EmptyNote(text: "Showing the first 250 of \(found.count). Type more to narrow it down.").flat() }
                }.plainList().scrollDismissesKeyboard(.immediately).accessibilityIdentifier("songs")
            } else {
                EmptyNote(text: found != nil ? "No songs found." : model.visible.isEmpty && model.loading ? "Loading the tracker…" : "Search \(count(model.visible.count, "song")) by title, era or notes.")
                Spacer()
            }
        }
        .onChange(of: model.eras.map(\.name)) { if era != "all", !model.eras.contains(where: { $0.name == era }) { era = "all" } }
        .task(id: "\(query)|\(era)|\(model.artist?.key ?? "")|\(model.section)|\(model.indexTurn)") {
            let empty = query.trimmingCharacters(in: .whitespaces).isEmpty
            if empty, era == "all" { found = nil; return }
            try? await Task.sleep(for: .milliseconds(60))
            if Task.isCancelled { return }
            let index = model.index, words = query, from = era, all = model.visible
            let list = await Task.detached { (empty ? all : index.find(words)).filter { from == "all" || $0.era == from } }.value
            if !Task.isCancelled { found = list }
        }
    }
}

struct MixScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @State private var picked: Set<String> = []
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SheetTop(title: "Mix", sub: "Shuffle several trackers together") { nav.open = false }
            if !model.mixing.isEmpty {
                let names = model.mixing.map { key in model.artists.first { $0.key == key }?.name ?? key }
                HStack(spacing: 10) {
                    (Text("Mixing ") + Text(names.prefix(3).joined(separator: ", ") + (names.count > 3 ? " +\(names.count - 3) more" : "")).bold()).font(.system(size: 13)).frame(maxWidth: .infinity, alignment: .leading)
                    Button { model.stopMix() } label: { Text("Stop").font(.system(size: 12.5)).padding(.horizontal, 13).frame(height: 32).background(.white.opacity(0.11), in: .capsule) }.buttonStyle(Press())
                }.padding(.horizontal, 13).padding(.vertical, 11).background(.white.opacity(0.06), in: .rect(cornerRadius: 12)).padding(.horizontal, side).padding(.bottom, 14)
            }
            PickBar(picked: picked.count, of: model.artists.count) { picked = Set(model.artists.map(\.key)) } clear: { picked = [] }.padding(.horizontal, side).padding(.bottom, 10)
            List {
                ForEach(model.artists) { artist in
                let on = picked.contains(artist.key)
                Button { if on { picked.remove(artist.key) } else { picked.insert(artist.key) } } label: {
                    HStack(spacing: 12) {
                        Checkbox(on: on, size: 21)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(artist.name).font(.system(size: 15, weight: .semibold)).lineLimit(1)
                            Text(count(artist.sections.count, "section")).font(.system(size: 12)).foregroundStyle(look.dim)
                        }
                        Spacer(minLength: 0)
                    }.frame(height: 56).line()
                }.buttonStyle(Press()).accessibilityAddTraits(on ? .isSelected : []).upTo(560).padding(.horizontal, side).flat()
                }
                if desk { go.upTo(560).padding(.horizontal, side).padding(.vertical, 16).flat() }
            }.plainList()
            .overlay(alignment: .bottom) { if !desk { LinearGradient(colors: [look.sheet.opacity(0), look.sheet], startPoint: .top, endPoint: .bottom).frame(height: 26).allowsHitTesting(false) } }
            if !desk { go.padding(.horizontal, side).padding(.bottom, 14) }
        }.onAppear { picked = model.mixPicked }
    }
    private var go: some View {
        VStack(spacing: 9) {
            GoBtn(text: picked.count > 1 ? "Shuffle \(picked.count) trackers" : "Shuffle") { model.startMix(picked) }.disabled(picked.isEmpty)
            if !model.mixStatus.isEmpty { Text(model.mixStatus).font(.system(size: 12.5)).foregroundStyle(look.dim) }
        }
    }
}

struct LinkBtn: View {
    let text: String, run: () -> Void
    @Environment(\.look) private var look
    var body: some View { Button(action: run) { Text(text).font(.system(size: 13, weight: .semibold)).foregroundStyle(look.accent).padding(.vertical, 13).contentShape(.rect) }.buttonStyle(Press()).padding(.vertical, -13) }
}
struct Checkbox: View {
    let on: Bool, size: CGFloat
    @Environment(\.look) private var look
    var body: some View {
        RoundedRectangle(cornerRadius: 6).fill(on ? look.accent : .clear).overlay { if on { Icon("check", size * 0.72).foregroundStyle(look.ink) } else { RoundedRectangle(cornerRadius: 6).strokeBorder(.white.opacity(0.26), lineWidth: 2) } }.frame(width: size, height: size)
    }
}
extension View {
    /** The site's thin line under a row. */
    func line() -> some View { frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect).overlay(alignment: .bottom) { Rectangle().fill(.white.opacity(0.07)).frame(height: 1) } }
}

struct BoardScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @State private var key: String?
    @State private var era: String?
    @State private var board: Reply?
    @State private var again = 0
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let official = model.artists.filter { !$0.custom }
        let artist = official.first { $0.key == key ?? model.artist?.key } ?? official.first
        VStack(alignment: .leading, spacing: 0) {
            SheetTop(title: "Leaderboards", sub: "Who has played each artist and era the most") { nav.open = false }
            if let artist {
                Menu { Picker("Artist", selection: Binding(get: { artist.key }, set: { key = $0; era = nil })) { ForEach(official) { Text($0.name).tag($0.key) } }.pickerStyle(.inline).labelsHidden() } label: {
                    HStack { Text(artist.name).font(.system(size: 16)); Spacer(); Icon("down", 14) }.foregroundStyle(look.text).padding(.horizontal, 16).frame(height: 46)
                        .background(.white.opacity(0.06), in: .rect(cornerRadius: 12)).overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(.white.opacity(0.14), lineWidth: 1) }
                }.menuStyle(.button).buttonStyle(.plain).upTo(640).padding(.horizontal, side).padding(.top, 4).accessibilityLabel("Artist")
                Group {
                    if let board { if board.ok { list(artist, board.json) } else { EmptyNote(text: "Couldn't load the leaderboard.", action: "Try again") { again += 1 }; Spacer() } }
                    else { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
                }
                .task(id: "\(artist.key)|\(era ?? "")|\(again)|\(model.username ?? "")") {
                    board = nil
                    let reply = await model.site.send("/api/leaderboard?artist=\(encode(artist.key))" + (era.map { "&era=\(encode($0))" } ?? ""))
                    if !Task.isCancelled { board = reply }
                }
            } else { EmptyNote(text: "Loading…"); Spacer() }
        }
    }
    private func plays(_ row: JSON) -> Int { (row["n"] as? NSNumber)?.intValue ?? 0 }
    private func note(_ text: String) -> some View { Text(text).font(.system(size: 12)).foregroundStyle(look.dim) }
    private func title(_ text: String) -> some View { Text(text).font(.system(size: 17, weight: .bold)).accessibilityAddTraits(.isHeader) }
    private static let medals = [Color(red: 1, green: 213 / 255, blue: 74 / 255), Color(red: 214 / 255, green: 221 / 255, blue: 230 / 255), Color(red: 224 / 255, green: 163 / 255, blue: 107 / 255)]

    private func list(_ artist: Artist, _ found: JSON) -> some View {
        let top = found["top"] as? [JSON] ?? [], eras = found["eras"] as? [JSON] ?? [], me = found["me"] as? JSON, mine = found["myEras"] as? JSON, listeners = (found["listeners"] as? NSNumber)?.intValue ?? top.count
        return ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 2) {
                    if era != nil { LinkBtn(text: "‹ All \(artist.name) eras") { era = nil }.padding(.bottom, 8) }
                    title(era ?? "Top \(artist.name) listeners")
                    note("\(count(listeners, "listener")) · counts songs played 30+ seconds")
                }.padding(.top, 24).padding(.bottom, 14)
                if model.username == nil {
                    Button { nav.sheet = .account } label: { Text("Log in to get on the leaderboards").font(.system(size: 14, weight: .semibold)).foregroundStyle(look.accent).frame(maxWidth: .infinity).frame(height: 39).background(look.surface, in: .rect(cornerRadius: 10)) }.buttonStyle(Press()).padding(.bottom, 8)
                }
                if top.isEmpty { EmptyNote(text: "Nobody is on this board yet.").padding(.horizontal, desk ? -side : 0) }
                ForEach(top.indices, id: \.self) { i in row(i + 1, top[i].text("username"), plays(top[i])).upTo(640) }
                if let me, let rank = Int(me.text("rank")), rank > top.count, let name = model.username { row(rank, name, plays(me)).upTo(640) }
                if era == nil, !eras.isEmpty {
                    VStack(alignment: .leading, spacing: 2) { title("Eras"); note("Tap an era for its full board") }.padding(.top, 28).padding(.bottom, 8)
                    ForEach(eras.indices, id: \.self) { i in
                        let name = eras[i].text("era"), own = mine?.text(name) ?? ""
                        Button { era = name } label: {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(name).font(.system(size: 14.5, weight: .bold)).lineLimit(1)
                                HStack(spacing: 10) { Text("👑 \(eras[i].text("username")) · \(plays(eras[i]).formatted())").foregroundStyle(look.soft58); if !own.isEmpty { Text("You: \(own)").foregroundStyle(look.accent) } }.font(.system(size: 12.5)).lineLimit(1)
                            }.padding(.horizontal, 12).padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading).background(.white.opacity(0.05), in: .rect(cornerRadius: 12))
                        }.buttonStyle(Press()).upTo(640).padding(.bottom, 6)
                    }
                }
            }.padding(.horizontal, side).padding(.bottom, 20)
        }
    }
    private func row(_ rank: Int, _ name: String, _ n: Int) -> some View {
        HStack(spacing: 12) {
            Text("\(rank)").font(.system(size: 15, weight: .heavy)).foregroundStyle(rank <= 3 ? Self.medals[rank - 1] : look.dim).frame(minWidth: 26)
            Text(name).font(.system(size: 15, weight: .semibold)).foregroundStyle(name == model.username ? look.accent : look.text).lineLimit(1)
            Spacer()
            Text(count(n, "play")).font(.system(size: 13)).foregroundStyle(look.soft58)
        }.monospacedDigit().padding(.horizontal, 4).frame(height: 39).line()
    }
}

/** The covers of a playlist: four of them, or the first one when there are fewer. */
struct PlaylistArt: View {
    let list: Playlist, size: CGFloat, corner: CGFloat
    @Environment(\.look) private var look
    var body: some View {
        let covers = firstCovers()
        Group {
            if covers.count == 4 {
                let half = size / 2
                VStack(spacing: 0) { ForEach([0, 2], id: \.self) { row in HStack(spacing: 0) { ForEach([row, row + 1], id: \.self) { Cover(era: covers[$0].0, url: covers[$0].1, size: half, corner: 0).id(covers[$0].1) } } } }
            } else if let one = covers.first { Cover(era: one.0, url: one.1, size: size, corner: 0).id(one.1) }
            else { Icon("note", size * 0.42).foregroundStyle(look.dim).frame(width: size, height: size).background(.white.opacity(0.08)) }
        }.clipShape(.rect(cornerRadius: corner)).accessibilityHidden(true)
    }
    private func firstCovers() -> [(String, String)] {
        var covers: [(String, String)] = []
        for song in list.songs {
            let url = model.coverFor(song.era, song)
            if !url.isEmpty, !covers.contains(where: { $0.1 == url }) { covers.append((song.era, url)) }
            if covers.count == 4 { break }
        }
        return covers
    }
}

struct LibraryScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    /** The page of what was played lately, which has no playlist's id. */
    static let recent = "recently played", downloads = "downloads"
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        ZStack(alignment: .top) {
            lists.opacity(nav.playlist.isEmpty ? 1 : 0).allowsHitTesting(nav.playlist.isEmpty).accessibilityHidden(!nav.playlist.isEmpty)
            if let id = nav.playlist.last { Group { if id == Self.recent { RecentScreen() } else if id == Self.downloads { DownloadsScreen() } else { PlaylistScreen(id: id) } }.background(desk ? .clear : look.sheet) }
        }
    }
    private var lists: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                SheetTop(title: "Library", sub: model.playlists.isEmpty ? "Saved on this device" : "\(count(model.playlists.count, "playlist")) · \(count(model.playlists.reduce(0) { $0 + $1.songs.count }, "song"))") { nav.open = false }.padding(.horizontal, -side)
                if !desk { Button { nav.playlist = [Self.recent] } label: {
                    HStack(spacing: 12) { Icon("recent", 21).foregroundStyle(look.accent); Text("Recently played").font(.system(size: 15.5, weight: .medium)); Spacer(); Icon("forward", 15).foregroundStyle(look.dim) }
                        .padding(.horizontal, 14).frame(height: 50).background(look.surface, in: .rect(cornerRadius: 14))
                }.buttonStyle(Press()) }
                if !desk { Button { nav.playlist = [Self.downloads] } label: {
                    HStack(spacing: 12) { Icon("get_app", 21).foregroundStyle(look.accent); Text("Downloads").font(.system(size: 15.5, weight: .medium)); Spacer(); if !model.downloads.items.isEmpty { Text(size(model.downloads.bytes)).font(.system(size: 14)).foregroundStyle(look.soft58) }; Icon("forward", 15).foregroundStyle(look.dim) }
                        .padding(.horizontal, 14).frame(height: 50).background(look.surface, in: .rect(cornerRadius: 14))
                }.buttonStyle(Press()).padding(.top, 8).accessibilityIdentifier("open-downloads") }
                HStack {
                    Text("Playlists").font(.system(size: 18, weight: .bold)).tracking(-0.4).accessibilityAddTraits(.isHeader)
                    Spacer()
                    Button { nav.newPlaylist() } label: { HStack(spacing: 5) { Icon("plus", 14); Text("New").font(.system(size: 13.5, weight: .bold)) }.foregroundStyle(look.accent).padding(.horizontal, 13).frame(height: 32).background(look.soft, in: .capsule).padding(.vertical, 6).contentShape(.rect) }
                        .buttonStyle(Press()).padding(.vertical, -6).accessibilityLabel("New playlist")
                }.upTo(620).padding(.top, desk ? 4 : 18).padding(.bottom, 4)
                if model.playlists.isEmpty { EmptyNote(text: "No playlists yet.\nMake one and add songs to it.").padding(.horizontal, desk ? -side : 0) }
                ForEach(model.playlists) { list in Button { nav.playlist = [list.id] } label: { PlaylistRow(list: list).hoverGround() }.buttonStyle(Press()) }
                Button { nav.ask = Ask(title: "Get a Shared Playlist", text: "Enter the code your friend sent you.", value: "", hint: "Six-character code", button: "Get") { code in Task { model.say(await model.getShared(code)) } } } label: { Text("Got a playlist code from a friend?").font(.system(size: 13, weight: .semibold)).foregroundStyle(look.dim).frame(maxWidth: .infinity, minHeight: 44, alignment: desk ? .leading : .center) }.buttonStyle(Press()).padding(.top, 8)
            }.padding(.horizontal, side).padding(.bottom, 20)
        }.accessibilityIdentifier("library")
    }
}

struct PlaylistRow: View {
    let list: Playlist
    @Environment(\.look) private var look
    var body: some View {
        HStack(spacing: 12) {
            PlaylistArt(list: list, size: 52, corner: 6)
            VStack(alignment: .leading, spacing: 2) { Text(list.name).font(.system(size: 15.5, weight: .medium)).tracking(-0.2).lineLimit(1); Text(count(list.songs.count, "song")).font(.system(size: 12.5)).foregroundStyle(look.soft58) }
        }.padding(.vertical, 9).line()
    }
}

private struct RecentScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(Nav.self) private var nav
    var body: some View {
        VStack(spacing: 0) {
            SheetTop(title: "Recently played", back: ("Library", { nav.playlist = [] })) { nav.open = false } end: {
                if !model.history.isEmpty { LinkBtn(text: "Clear") { let before = model.history; model.saveHistory([]); model.say("Recently played cleared", "Undo") { model.saveHistory(before) } } }
            }
            if model.history.isEmpty { EmptyNote(text: "No listening history yet."); Spacer() } else {
                List(Array(model.history.enumerated()), id: \.offset) { _, song in SongRow(song: song, cover: true, showEra: true) { model.play(song) }.flat() }.plainList().accessibilityIdentifier("history")
            }
        }
    }
}

private struct PlaylistScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let id: String
    @State private var adding = false
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        if let list = model.playlists.first(where: { $0.id == id }) {
            if adding { AddSongs(list: list) { adding = false } } else {
                List {
                    VStack(alignment: .leading, spacing: 0) {
                        SheetTop(title: list.name, sub: count(list.songs.count, "song"), back: ("Library", { nav.playlist = [] })) { nav.open = false }.padding(.horizontal, -side)
                        HStack(spacing: 18) {
                            PlaylistArt(list: list, size: desk ? 190 : 136, corner: 8).shadow(color: .black.opacity(0.55), radius: 22, y: 18)
                            VStack(alignment: .leading, spacing: 14) {
                                PlayRow { model.play(list, from: nil, shuffled: false) } shuffle: { model.play(list, from: nil, shuffled: true) }.disabled(list.songs.isEmpty)
                                VStack(alignment: .leading, spacing: 8) {
                                    HStack(spacing: 14) { tool("Add songs") { adding = true }; tool("Share") { Task { if let done = await model.share(list) { nav.ask = Ask(title: done.code, text: done.text, button: "Done", cancel: false) { _ in } } } }; tool("Rename") { nav.ask = Ask(title: "Rename Playlist", value: list.name, button: "Save") { model.rename(list, $0) } } }
                                    HStack(spacing: 14) { tool("Download") { model.downloads.add(list.songs) }; tool("Delete", Color(red: 1, green: 0.42, blue: 0.42)) { nav.ask = Ask(title: "Delete Playlist?", text: "\"\(list.name)\" will be removed from this device.", button: "Delete", danger: true) { _ in nav.playlist = []; model.delete(list) } } }
                                }
                            }
                        }
                    }.padding(.horizontal, side).padding(.bottom, 12).flat()
                    if list.songs.isEmpty { EmptyNote(text: "No songs in here yet.").flat() }
                    ForEach(Array(list.songs.enumerated()), id: \.offset) { i, song in SongRow(song: song, number: i + 1, showEra: true, playlist: list) { model.play(list, from: song) }.flat() }
                }.plainList().accessibilityIdentifier("songs")
            }
        } else { VStack { SheetTop(title: "Library", back: ("Library", { nav.playlist = [] })) { nav.open = false }; EmptyNote(text: "This playlist is gone."); Spacer() } }
    }
    private func tool(_ text: String, _ tint: Color? = nil, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { Text(text).font(.system(size: 13, weight: .semibold)).foregroundStyle(tint ?? look.soft58).fixedSize().padding(.vertical, 12).contentShape(.rect) }.buttonStyle(Press()).padding(.vertical, -10)
    }
}

private struct AddSongs: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let list: Playlist, back: () -> Void
    @State private var query = ""
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let words = query.lowercased().trimmingCharacters(in: .whitespaces), found = words.isEmpty ? model.visible : model.visible.filter { $0.name.lowercased().contains(words) }
        VStack(spacing: 0) {
            SheetTop(title: "Add Songs", sub: list.name, back: (list.name, back)) { nav.open = false }
            SearchField(hint: "Find songs to add", text: $query).upTo(520).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, side).padding(.bottom, 8)
            if found.isEmpty { EmptyNote(text: "No songs found."); Spacer() } else {
                List(Array(found.prefix(300).enumerated()), id: \.offset) { _, song in
                    let there = list.songs.contains(song)
                    SongRow(song: song, cover: true, showEra: true, end: AnyView(RoundBtn(icon: there ? "check" : "plus", label: "Add to playlist", tint: look.accent, ground: look.surfaceHigh) { if !there { model.add(song, to: list) } }.disabled(!model.rules.playable(song)))) { model.play(song) }.flat()
                }.plainList()
            }
        }
    }
}
