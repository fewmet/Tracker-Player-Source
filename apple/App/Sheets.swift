import Core
import SwiftUI

struct SheetView: View {
    @Environment(\.boxed) private var boxed
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let sheet: Sheet
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        Group {
            switch sheet {
            case .artists: ArtistsSheet()
            case .account: AccountSheet()
            case .look: Panel(title: "Lyrics look") { LyricsLookSettings() }
            case .info(let song): SongInfo(song: song)
            case .addTo(let song): AddTo(song: song)
            case .tracker(let artist): TrackerSheet(artist: artist)
            case .menu(let song, let playlist): SongActions(song: song, playlist: playlist)
            case .report(let song): ReportSheet(song: song)
            case .sound: Panel(title: "Sound") { SoundScreen() }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: boxed ? nil : .infinity, alignment: .top)
        #if os(iOS)
        .presentationDetents(menu ? [.height(menuTall)] : tall ? [.large] : [.medium, .large]).presentationDragIndicator(.hidden).presentationCornerRadius(20)
        #endif
        .presentationBackground(look.sheet)
    }
    private var menu: Bool { if case .menu = sheet { true } else { false } }
    private var menuTall: CGFloat { if case .menu(let song, let playlist) = sheet { SongActions.tall(song, playlist) } else { 0 } }
    private var tall: Bool { switch sheet { case .artists, .info, .tracker, .account, .report, .sound: true; default: false } }
}

/** The bar at the top of a sheet of the site. */
struct Grabber: View { var body: some View { Capsule().fill(.white.opacity(0.22)).frame(width: 36, height: 5).padding(.top, 11).padding(.bottom, 13).frame(maxWidth: .infinity).accessibilityHidden(true) } }

/** What can be done with a song, behind its three dots. */
struct SongActions: View {
    @Environment(\.boxed) private var boxed
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let song: Song
    var playlist: Playlist?
    /** The small one over the player bar. */
    var bar = false
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL

    private struct Row: Identifiable { let id: String, icon: String; var danger = false; let run: () -> Void }
    private var rows: [Row] {
        let playable = model.rules.playable(song)
        var all = [Row(id: "Song info", icon: "info") { nav.sheet = .info(song) }]
        if playable, song != model.current { all += [Row(id: "Play next", icon: "play_next") { done(); model.playNext(song) }, Row(id: "Add to queue", icon: "to_queue") { done(); model.addToQueue(song) }] }
        all.append(Row(id: "Add to playlist", icon: "add_to_playlist") { nav.sheet = .addTo(song) })
        if let playlist { all.append(Row(id: "Remove from \(playlist.name)", icon: "delete", danger: true) { done(); model.remove(song, from: playlist) }) }
        all.append(Row(id: "Go to \(song.era)", icon: "eras") { nav.show(song) })
        all.append(Row(id: "Copy song link", icon: "link") { done(); copy(model.link(song)); model.say("Song link copied") })
        if song.trackerCellLink.hasPrefix("https://"), let url = URL(string: song.trackerCellLink) { all.append(Row(id: "Open in tracker", icon: "tracker") { done(); openURL(url) }) }
        if song == model.current { all.append(Row(id: "Lyrics", icon: "lyrics") { done(); nav.lyrics = true }) }
        if song == model.current { all.append(Row(id: "Sound", icon: "sound") { nav.sheet = .sound }) }
        if model.downloads.has(song) || model.downloads.isWaiting(song) { all.append(Row(id: "Remove download", icon: "delete") { done(); model.downloads.remove(song); model.say("Download removed") }) }
        else if playable, Downloads.can(song) { all.append(Row(id: "Download for offline", icon: "get_app") { done(); model.downloads.add([song]) }) }
        if playable, Downloads.can(song) { all.append(Row(id: model.edits.of(song) == nil ? "Edit song" : "Change your edit", icon: "edit") { done(); nav.editing = song }) }
        if song == model.current, !model.lastFm.key.isEmpty, !model.lastFm.auto, !model.lastFm.sent { all.append(Row(id: "Scrobble to Last.fm", icon: "scrobble") { done(); model.lastFm.scrobble() }) }
        if playable, song.link.hasPrefix("/") { all.append(Row(id: "Download (tagged)", icon: "save") { done(); model.say("Saving…"); Task { model.say(await saveSong(song)) } }) }
        if song.originalLink.hasPrefix("http"), let url = URL(string: song.originalLink) { all.append(Row(id: "Direct download link", icon: "open_out") { done(); openURL(url) }) }
        all.append(Row(id: "Report a problem", icon: "notice") { nav.sheet = .report(song) })
        return all
    }
    private func done() { nav.sheet = nil }
    @MainActor static func tall(_ song: Song, _ playlist: Playlist?) -> CGFloat { CGFloat(SongActions(song: song, playlist: playlist).count) * 50 + 108 }
    private var count: Int {
        let playable = model.rules.playable(song)
        return 5 + (playable && song != model.current ? 2 : 0) + (playlist == nil ? 0 : 1) + (song.trackerCellLink.hasPrefix("https://") ? 1 : 0) + (song == model.current ? 2 : 0) + (playable && song.link.hasPrefix("/") ? 1 : 0) + (playable && Downloads.can(song) || model.downloads.has(song) || model.downloads.isWaiting(song) ? 1 : 0) + (song.originalLink.hasPrefix("http") ? 1 : 0)
    }
    /** The site's small menu over the player bar: other words, another order, and the icons on the right. */
    private var small: some View {
        let first = ["Song info", "Add to playlist", "Go to \(song.era)", "Lyrics", "Sound", "Copy song link", "Scrobble to Last.fm"], last = ["Download for offline", "Remove download", "Download (tagged)", "Direct download link", "Open in tracker", "Report a problem"]
        let all = rows, shown = (first + last).compactMap { id in all.first { $0.id == id } }
        return VStack(spacing: 0) {
            ForEach(shown) { row in
                if row.id != shown.first?.id { Rectangle().fill(row.id == shown.first { last.contains($0.id) }?.id ? .black.opacity(0.22) : .white.opacity(0.08)).frame(height: row.id == shown.first { last.contains($0.id) }?.id ? 6 : 1) }
                Button { nav.menu = false; row.run() } label: {
                    HStack(spacing: 12) { Text(row.icon == "eras" ? "Go to era" : row.icon == "scrobble" ? "Scrobble" : row.id).font(.system(size: 14.5, weight: .medium)).tracking(-0.2).foregroundStyle(look.text); Spacer(minLength: 0); Icon(row.icon, 17, slot: row.icon == "eras" ? "actEra" : row.icon == "lyrics" ? "actLyrics" : nil).foregroundStyle(look.accent) }
                        .padding(.horizontal, 14).frame(height: 46).hoverGround(.white.opacity(0.07), 0, always: true)
                }.buttonStyle(Press())
            }
        }
        .frame(width: 248).background { Rectangle().fill(.ultraThinMaterial).overlay(look.dialog.opacity(0.86)) }.clipShape(.rect(cornerRadius: 14)).overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(.white.opacity(0.12), lineWidth: 1).allowsHitTesting(false) }.shadow(color: .black.opacity(0.55), radius: 23, y: 20)
    }
    var body: some View { if bar { small } else { large } }
    private var large: some View {
        VStack(alignment: .leading, spacing: 0) {
            Grabber()
            HStack(spacing: 12) {
                Cover(era: song.era, url: model.coverFor(song.era, song), size: 52, corner: 6)
                VStack(alignment: .leading, spacing: 4) { Text(songHeading(song, model.titles)).font(.system(size: 15, weight: .semibold)).tracking(-0.2).lineLimit(1); SongFacts(song: song, showEra: true) }
            }.padding(.bottom, 12).frame(maxWidth: .infinity, alignment: .leading).overlay(alignment: .bottom) { Rectangle().fill(look.hair).frame(height: 1) }.padding(.bottom, 6)
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(rows) { row in
                        Button(action: row.run) { HStack(spacing: 14) { Icon(row.icon, 20, slot: row.icon == "eras" ? "actEra" : row.icon == "lyrics" ? "actLyrics" : nil).foregroundStyle(row.danger ? Color(red: 1, green: 0.42, blue: 0.42) : look.soft58); Text(row.id).font(.system(size: 15.5, weight: .medium)).foregroundStyle(row.danger ? Color(red: 1, green: 0.42, blue: 0.42) : look.text).lineLimit(1); Spacer(minLength: 0) }.padding(.horizontal, 5).frame(height: 50) }.buttonStyle(Press())
                    }
                }
            }.scrollBounceBehavior(.basedOnSize).frame(maxHeight: boxed ? CGFloat(rows.count) * 50 : .infinity).padding(.bottom, boxed ? 12 : 0)
        }.padding(.horizontal, side)
    }
}

private struct Panel<Content: View>: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    let title: String
    var sub = ""
    @ViewBuilder let content: () -> Content
    @State private var tall: CGFloat = 0
    @Environment(Nav.self) private var nav
    @Environment(\.boxed) private var boxed
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Grabber()
            SheetTop(title: title, sub: sub) { nav.sheet = nil }
            ScrollView { VStack(alignment: .leading, spacing: 14, content: content).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 20).padding(.top, 6).padding(.bottom, 24).onGeometryChange(for: CGFloat.self) { $0.size.height } action: { tall = $0 } }.frame(maxHeight: boxed ? tall : .infinity)
        }
    }
}

private struct MenuRow: View {
    let icon: String, label: String
    let run: () -> Void
    @Environment(\.look) private var look
    var body: some View {
        Button(action: run) { HStack(spacing: 16) { Image(systemName: icon).font(.system(size: 20)).foregroundStyle(look.muted).frame(width: 26); Text(label).font(.row).lineLimit(1); Spacer(minLength: 0) }.frame(minHeight: 48) }.buttonStyle(Press())
    }
}

private struct Field: View {
    let hint: String
    @Binding var text: String
    var limit = 400, secret = false
    var done: () -> Void = {}
    @FocusState private var typing: Bool
    @Environment(\.look) private var look
    var body: some View {
        Group {
            if secret { SecureField("", text: $text, prompt: Text(hint).foregroundStyle(look.dim)) } else { TextField("", text: $text, prompt: Text(hint).foregroundStyle(look.dim)) }
        }
        .focused($typing).font(.system(size: 16)).textFieldStyle(.plain).autocorrectionDisabled().onSubmit(done).accessibilityLabel(hint)
        #if os(iOS)
        .textInputAutocapitalization(.never)
        #endif
        .padding(.horizontal, 14).frame(height: 47).background(.white.opacity(0.06), in: .rect(cornerRadius: 12)).overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(typing ? look.accent : .white.opacity(0.14)).allowsHitTesting(false) }.contentShape(.rect).onTapGesture { typing = true }
        .onChange(of: text) { if text.count > limit { text = String(text.prefix(limit)) } }
    }
}

private struct SongInfo: View {
    let song: Song
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    var body: some View {
        let (title, credits) = listTitle(song, model.titles)
        let facts = [("Era", song.era), ("Type", song.type), ("Quality", song.quality), ("Available", song.availableLength), ("Length", song.length), ("Date", song.date), ("Section", song.section)].filter { !$0.1.isEmpty }
        let links = [("Open in tracker", song.trackerCellLink.hasPrefix("https://") ? song.trackerCellLink : ""), ("Direct download link", song.originalLink.hasPrefix("http") ? song.originalLink : "")].filter { !$0.1.isEmpty }
        Panel(title: "Song info") {
            HStack(spacing: 16) {
                Cover(era: song.era, url: model.coverFor(song.era, song), size: 112, corner: 10)
                VStack(alignment: .leading, spacing: 5) {
                    Text(title).font(.system(size: 20, weight: .bold)).tracking(-0.3)
                    Text([credits, "\(model.artistOf(song)) · \(song.era)"].filter { !$0.isEmpty }.joined(separator: "\n")).font(.system(size: 14)).lineSpacing(3).foregroundStyle(look.soft58)
                }
            }.padding(.bottom, 4)
            if !song.notes.isEmpty { SetGroup("Notes") { Text(song.notes).font(.system(size: 15)).lineSpacing(3).textSelection(.enabled).padding(.vertical, 12).frame(maxWidth: .infinity, alignment: .leading) } }
            SetGroup("Details") { ForEach(facts, id: \.0) { label, value in HStack(alignment: .top) { Text(label); Spacer(minLength: 16); Text(value).foregroundStyle(look.soft58).multilineTextAlignment(.trailing).textSelection(.enabled) }.font(.system(size: 15)).padding(.vertical, 12) } }
            if !links.isEmpty { SetGroup("Links") { ForEach(links, id: \.0) { label, address in Button { if let url = URL(string: address) { openURL(url) } } label: { Text(label).font(.system(size: 15)).foregroundStyle(look.accent).frame(maxWidth: .infinity, minHeight: 48, alignment: .leading) }.buttonStyle(Press()) } } }
        }
    }
}

private struct AddTo: View {
    let song: Song
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let (title, credits) = listTitle(song, model.titles)
        Panel(title: "Add to playlist") {
            Text([title, credits].filter { !$0.isEmpty }.joined(separator: "\n")).font(.system(size: 13, weight: .semibold)).foregroundStyle(look.soft58).padding(.top, -6)
            VStack(spacing: 0) {
                Button { nav.newPlaylist(song) } label: { HStack(spacing: 12) { Icon("plus", 22).foregroundStyle(look.accent).frame(width: 52, height: 52).background(look.surfaceHigh, in: .rect(cornerRadius: 6)); Text("New playlist").font(.system(size: 15.5, weight: .medium)); Spacer() }.padding(.vertical, 9).contentShape(.rect) }.buttonStyle(Press())
                if model.playlists.isEmpty { EmptyNote(text: "No playlists yet.") }
                ForEach(model.playlists) { list in Button { nav.sheet = nil; model.add(song, to: list) } label: { PlaylistRow(list: list).overlay(alignment: .trailing) { if list.songs.contains(song) { Icon("check", 20).foregroundStyle(look.accent) } } }.buttonStyle(Press()) }
            }
        }
    }
}

private struct ArtistsSheet: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @State private var edit = false
    @State private var query = ""
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let words = query.lowercased().trimmingCharacters(in: .whitespaces), shown = words.isEmpty || edit ? model.artists : model.artists.filter { $0.name.lowercased().contains(words) }
        VStack(alignment: .leading, spacing: 0) {
            Grabber()
            SheetTop(title: "Trackers") { nav.sheet = nil } end: { LinkBtn(text: edit ? "Done" : "Edit") { edit.toggle() } }
            if edit {
                HStack(spacing: 16) {
                    LinkBtn(text: "+ Add your own tracker") { nav.sheet = .tracker(nil) }
                    if model.hiddenCount > 0 { LinkBtn(text: "Show removed") { model.showRemoved() } }
                    LinkBtn(text: "Reset order") { model.resetOrder() }
                }.padding(.horizontal, side).padding(.vertical, 8)
            } else { SearchField(hint: "Find an artist", text: $query).padding(.horizontal, side).padding(.bottom, 8) }
            List {
                ForEach(shown) { artist in
                    let on = artist.key == model.artist?.key, first = model.firstTracker == artist.key
                    HStack(spacing: 0) {
                        Button { if edit { return }; nav.sheet = nil; nav.era = []; if !on { model.open(artist) } } label: {
                            HStack(spacing: 12) {
                                Cover(era: artist.name, url: model.photos[artist.key] ?? "", size: 38, corner: 19)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(artist.name).font(.system(size: 15.5, weight: .medium)).tracking(-0.2).lineLimit(1)
                                    if !artist.credits.isEmpty { Text("Maintained by: \(artist.credits)").font(.system(size: 14)).foregroundStyle(look.soft58).lineLimit(2).multilineTextAlignment(.leading) }
                                    Text(count(artist.sections.count, "section") + (first ? " · opens by default" : "")).font(.system(size: 12.5)).foregroundStyle(look.soft58).lineLimit(1)
                                }
                                Spacer(minLength: 0)
                                if on, !edit { Icon("check", 20).foregroundStyle(look.accent) }
                            }
                        }.buttonStyle(Press()).accessibilityIdentifier("tracker-\(artist.key)")
                        if edit {
                            if artist.custom { RoundBtn(icon: "edit", label: "Edit \(artist.name)", tint: look.soft58) { nav.sheet = .tracker(artist) }.padding(.horizontal, 5) }
                            RoundBtn(icon: "remove", label: "Remove \(artist.name)", drawing: 15, tint: look.soft58) { model.removeArtist(artist) }.padding(.horizontal, 5)
                            Icon("drag", 18).foregroundStyle(look.dim).frame(width: 36, height: 44)
                        }
                    }.padding(.vertical, 8).frame(minHeight: 66).line().padding(.horizontal, side).flat().moveDisabled(!edit)
                }.onMove { model.moveArtists($0, $1) }
                if shown.isEmpty { EmptyNote(text: "No artists found.").flat() }
            }.plainList()
        }
    }
}

private struct TrackerSheet: View {
    struct Row: Identifiable { let id = UUID(); var name = "", link = "" }
    let artist: Artist?
    @State private var name: String
    @State private var link: String
    @State private var tabs: [Row]
    @State private var wrong: String?
    @State private var busy = false
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    init(artist: Artist?) {
        self.artist = artist
        func address(_ gid: String) -> String { "https://docs.google.com/spreadsheets/d/\(artist?.sheetId ?? "")/edit#gid=\(gid)" }
        _name = State(initialValue: artist?.name ?? "")
        _link = State(initialValue: artist.map { address($0.sections[0].gid) } ?? "")
        _tabs = State(initialValue: artist?.sections.map { Row(name: $0.name, link: address($0.gid)) } ?? [Row(name: "Unreleased")])
    }
    var body: some View {
        Panel(title: artist == nil ? "Add a Tracker" : "Edit Tracker", sub: "Only you see trackers you add") {
            VStack(alignment: .leading, spacing: 12) {
                VStack(alignment: .leading, spacing: 6) { label("Name"); Field(hint: "e.g. Lil Tecca", text: $name, limit: 60) }
                VStack(alignment: .leading, spacing: 6) { label("Google Sheet link"); Field(hint: "https://docs.google.com/spreadsheets/d/...", text: $link) }
                Text("Open the tracker in Google Sheets and copy the address. For each tab you want (Unreleased, Released...), click that tab and copy the address again - it ends in \(Text("gid=").bold().foregroundStyle(look.muted)) and a number.").font(.system(size: 12.5)).lineSpacing(3).foregroundStyle(look.dim)
                ForEach($tabs) { $tab in
                    HStack(spacing: 8) {
                        Field(hint: "Tab name", text: $tab.name, limit: 60).frame(width: 122)
                        Field(hint: "Link to that tab (ends in gid=...)", text: $tab.link)
                        Button { if tabs.count > 1 { tabs.removeAll { $0.id == tab.id } } } label: { Icon("close", 11).foregroundStyle(red).frame(width: 30, height: 30).background(.white.opacity(0.08), in: .circle).padding(.vertical, 7).contentShape(.rect) }.buttonStyle(Press()).accessibilityLabel("Remove tab")
                    }
                }
                LinkBtn(text: "+ Add another tab") { tabs.append(Row(name: tabs.count == 1 ? "Released" : "")) }.frame(maxWidth: .infinity).padding(.vertical, 6)
                Text(wrong ?? " ").font(.system(size: 13)).foregroundStyle(red)
                MainButton(text: busy ? "Checking the sheet..." : "Save tracker") {
                    busy = true
                    Task {
                        wrong = await model.addTracker(name: name, link: link, tabs: tabs.map { ($0.name, $0.link) }, key: artist?.key)
                        busy = false
                        if wrong == nil { nav.sheet = nil; nav.era = []; nav.tab = .eras; model.say("\(name.trimmingCharacters(in: .whitespaces)) added") }
                    }
                }.disabled(busy)
            }
        }
    }
    private func label(_ text: String) -> some View { Text(text).font(.system(size: 13, weight: .semibold)).foregroundStyle(look.muted) }
}
/** The site's red for things that went wrong or can't be undone. */
private let red = Color(red: 1, green: 107 / 255, blue: 107 / 255)

private struct ReportSheet: View {
    let song: Song?
    /** What was typed stays until it is sent, also when the sheet is pulled away by accident. */
    @AppStorage("app.reportText") private var text = ""
    @AppStorage("app.reportContact") private var contact = ""
    @State private var withSong = true
    @State private var wrong = ""
    @State private var busy = false
    @FocusState private var typing: Bool
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        Panel(title: "Report a problem") {
            TextField("", text: $text, prompt: Text("What went wrong?").foregroundStyle(look.dim), axis: .vertical)
                .focused($typing).lineLimit(5...10).font(.system(size: 16)).textFieldStyle(.plain).accessibilityLabel("What went wrong").accessibilityIdentifier("report-text")
                .padding(14).background(.white.opacity(0.06), in: .rect(cornerRadius: 12)).overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(typing ? look.accent : .white.opacity(0.14)).allowsHitTesting(false) }.contentShape(.rect).onTapGesture { typing = true }
                .onChange(of: text) { if text.count > 1500 { text = String(text.prefix(1500)) } }
            Field(hint: "Discord name, if you want an answer", text: $contact, limit: 80)
            if let song {
                Button { withSong.toggle() } label: {
                    HStack(spacing: 12) {
                        Image(systemName: withSong ? "checkmark.square.fill" : "square").font(.system(size: 22)).foregroundStyle(withSong ? look.accent : look.muted)
                        Text("Include the song: \(Text(songHeading(song, model.titles)).bold().foregroundStyle(look.text))").font(.system(size: 14)).foregroundStyle(look.muted).multilineTextAlignment(.leading)
                        Spacer(minLength: 0)
                    }.frame(minHeight: 44).contentShape(.rect)
                }.buttonStyle(Press()).accessibilityAddTraits(withSong ? .isSelected : [])
            }
            Text("Also sends \(model.username == nil ? "" : "your username, ")the app's version and your system's version.").font(.system(size: 14)).lineSpacing(3).foregroundStyle(look.muted)
            if !wrong.isEmpty { Text(wrong).font(.system(size: 14)).foregroundStyle(red) }
            MainButton(text: busy ? "Sending..." : "Send report") {
                busy = true; wrong = ""
                Task {
                    let problem = await model.report(text, contact: contact, song: withSong ? song : nil)
                    busy = false
                    if let problem { wrong = problem; return }
                    text = ""
                    if case .report = nav.sheet { nav.sheet = nil }
                    model.say("Report sent. Thanks")
                }
            }.disabled(busy).accessibilityIdentifier("report-send")
        }
    }
}

private struct AccountSheet: View {
    enum Mode { case login, new, password, delete }
    @State private var mode = Mode.login
    @State private var name = ""
    @State private var password = ""
    @State private var next = ""
    @State private var again = ""
    @State private var wrong = ""
    @State private var note = ""
    @State private var busy = false
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        Panel(title: "Account") {
            VStack(alignment: .leading, spacing: 10) {
                if let who = model.username {
                    if mode == .password {
                        text(Text("Changing your password logs you out everywhere else."))
                        Field(hint: "Current password", text: $password, limit: 200, secret: true).textContentType(.password)
                        Field(hint: "New password (8+ characters)", text: $next, limit: 200, secret: true).textContentType(.newPassword)
                        Field(hint: "New password again", text: $again, limit: 200, secret: true).textContentType(.newPassword)
                        problem
                        MainButton(text: "Change password") {
                            if next != again { wrong = "The new passwords don't match."; return }
                            run { await model.changePassword(password, next) } done: { note = "Password changed." }
                        }.disabled(busy)
                        second("Back") { go(.login) }
                    } else if mode == .delete {
                        text(Text("This deletes your account, synced playlists, your saved design, synced edited songs and leaderboard spots for good. Playlists, edited songs and the design already on this device stay here."))
                        Field(hint: "Password", text: $password, limit: 200, secret: true).textContentType(.password)
                        problem
                        second("Delete my account", danger: true) { run { await model.deleteAccount(password) } done: { model.say("Account deleted") } }.disabled(busy)
                        second("Back") { go(.login) }
                    } else {
                        text(Text("Logged in as \(Text(who).bold().foregroundStyle(look.text)). Your playlists, settings, design and edited songs follow you to any device you log in on."))
                        if !note.isEmpty { Text(note).font(.system(size: 13)).foregroundStyle(look.accent) }
                        second("Change password") { go(.password) }
                        second("Log out") { run { await model.logOut(); return nil } done: { model.say("Logged out - your playlists stay on this device") } }.disabled(busy).accessibilityIdentifier("logout")
                        second("Delete account", danger: true) { go(.delete) }
                    }
                } else {
                    let new = mode == .new
                    HStack(spacing: 6) { tab("Log in", !new) { go(.login) }; tab("Create account", new) { go(.new) } }
                    text(Text(new ? "Pick a username - it shows on the leaderboards. No email needed." : "Log in to get your playlists, settings, design and edited songs on this device."))
                    Field(hint: "Username", text: $name, limit: 20).textContentType(.username).accessibilityIdentifier("username")
                    Field(hint: new ? "Password (8+ characters)" : "Password", text: $password, limit: 200, secret: true).textContentType(new ? .newPassword : .password).accessibilityIdentifier("password")
                    if new { Field(hint: "Type the password again", text: $again, limit: 200, secret: true).textContentType(.newPassword) }
                    problem
                    MainButton(text: busy ? (new ? "Creating..." : "Logging in...") : new ? "Create account" : "Log in") {
                        if new, password != again { wrong = "The passwords don't match."; return }
                        if name.isEmpty || password.isEmpty { wrong = "Type your username and password."; return }
                        run { await model.enter(name, password, create: new) } done: { nav.sheet = nil; if model.toast == nil { model.say(new ? "Account created - welcome, \(model.username ?? "")" : "Logged in as \(model.username ?? "")") } }
                    }.disabled(busy).accessibilityIdentifier("enter")
                    if new { Text("Forgot passwords can't be reset by email, so keep it somewhere safe.").font(.system(size: 12)).foregroundStyle(look.dim) }
                }
            }
        }
    }
    private func text(_ text: Text) -> some View { text.font(.system(size: 14)).lineSpacing(3).foregroundStyle(look.muted).padding(.vertical, 4) }
    private var problem: some View { Text(wrong.isEmpty ? " " : wrong).font(.system(size: 13)).foregroundStyle(red) }
    private func tab(_ name: String, _ on: Bool, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { Text(name).font(.system(size: 14, weight: .semibold)).foregroundStyle(on ? look.ink : look.text).frame(maxWidth: .infinity).frame(height: 37).background(on ? look.accent : .white.opacity(0.06), in: .rect(cornerRadius: 10)).padding(.vertical, 4).contentShape(.rect) }.buttonStyle(Press()).padding(.vertical, -4).accessibilityAddTraits(on ? .isSelected : [])
    }
    private func second(_ name: String, danger: Bool = false, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { Text(name).font(.system(size: 15, weight: .bold)).foregroundStyle(danger ? red : look.text).frame(maxWidth: .infinity).frame(height: 46).background(danger ? Color(red: 1, green: 90 / 255, blue: 90 / 255).opacity(0.14) : .white.opacity(0.08), in: .rect(cornerRadius: 12)) }.buttonStyle(Press())
    }
    private func go(_ to: Mode) { mode = to; wrong = ""; note = ""; password = ""; next = ""; again = "" }
    private func run(_ work: @escaping () async -> String?, done: @escaping () -> Void) {
        busy = true; wrong = ""
        Task { let problem = await work(); busy = false; if let problem { wrong = problem } else { go(.login); done() } }
    }
}

// MARK: settings

/** The site's switch. */
struct SiteSwitch: ToggleStyle {
    let look: Palette
    func makeBody(configuration: Configuration) -> some View {
        Button { configuration.isOn.toggle() } label: {
            HStack(spacing: 14) {
                configuration.label.frame(maxWidth: .infinity, alignment: .leading)
                Capsule().fill(configuration.isOn ? look.accent : .white.opacity(0.18)).frame(width: 44, height: 26)
                    .overlay(alignment: configuration.isOn ? .trailing : .leading) { Circle().fill(.white).frame(width: 22, height: 22).shadow(color: .black.opacity(0.35), radius: 2.5, y: 2).padding(2) }
                    .animation(.easeOut(duration: 0.18), value: configuration.isOn)
            }.contentShape(.rect)
        }.buttonStyle(.plain).accessibilityRepresentation { Toggle(isOn: configuration.$isOn) { configuration.label } }
    }
}

/** A heading with a card of rows, and a thin line between the rows. */
struct SetGroup<Content: View>: View {
    let title: String
    @ViewBuilder let content: () -> Content
    @Environment(\.look) private var look
    init(_ title: String, @ViewBuilder content: @escaping () -> Content) { self.title = title; self.content = content }
    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Capitals(title).padding(.leading, 4).accessibilityAddTraits(.isHeader)
            VStack(spacing: 0) {
                Group(subviews: content()) { rows in ForEach(rows) { row in row; if row.id != rows.last?.id { Rectangle().fill(look.hair).frame(height: 1) } } }
            }.padding(.horizontal, 14).background(look.surface, in: .rect(cornerRadius: 14))
        }
    }
}
struct RowText: View {
    let label: String
    var note: String?
    @Environment(\.look) private var look
    var body: some View { VStack(alignment: .leading, spacing: 2) { Text(label).font(.system(size: 15, weight: .medium)); if let note { Text(note).font(.system(size: 12)).foregroundStyle(look.dim) } }.frame(maxWidth: .infinity, alignment: .leading).multilineTextAlignment(.leading) }
}
struct Switched: View {
    let label: String
    var note: String?
    let on: Bool
    let change: (Bool) -> Void
    @Environment(\.look) private var look
    var body: some View { Toggle(isOn: Binding(get: { on }, set: change)) { RowText(label: label, note: note) }.toggleStyle(SiteSwitch(look: look)).frame(minHeight: note == nil ? 52 : 60) }
}
struct GoRow: View {
    let label: String
    var note: String?
    let run: () -> Void
    @Environment(\.look) private var look
    var body: some View { Button(action: run) { HStack(spacing: 14) { RowText(label: label, note: note); Icon("forward", 15).foregroundStyle(look.dim) }.frame(minHeight: note == nil ? 51 : 60).contentShape(.rect) }.buttonStyle(Press()) }
}
struct PickRow: View {
    let label: String, value: String, choices: [(id: String, name: String)]
    let change: (String) -> Void
    @Environment(\.look) private var look
    var body: some View {
        HStack(spacing: 14) {
            RowText(label: label)
            Menu { Picker(label, selection: Binding(get: { value }, set: change)) { ForEach(choices, id: \.id) { Text($0.name).tag($0.id) } }.pickerStyle(.inline).labelsHidden() } label: {
                HStack(spacing: 5) { Text(choices.first { $0.id == value }?.name ?? "").font(.system(size: 15, weight: .semibold)).lineLimit(1); Icon("down", 12).foregroundStyle(look.dim) }.foregroundStyle(look.accent).frame(minHeight: 44).contentShape(.rect)
            }.menuStyle(.button).buttonStyle(.plain).accessibilityLabel(label)
        }.frame(minHeight: 52)
    }
}
struct SmallPill: View {
    let text: String, run: () -> Void
    @Environment(\.look) private var look
    var body: some View { Button(action: run) { Text(text).font(.system(size: 13, weight: .semibold)).tracking(-0.1).lineLimit(1).padding(.horizontal, 14).frame(height: 32).background(look.surfaceHigh, in: .capsule).padding(.vertical, 6).contentShape(.rect) }.buttonStyle(Press()).padding(.vertical, -6) }
}

private struct LyricsLookSettings: View {
    var body: some View {
        let style = model.lyricsLook
        SetGroup("Lyrics") {
            Switched(label: "Big cover", note: "Large cover art and title beside the lyrics", on: style.cover) { on in model.changeLyricsLook { $0.cover = on } }
            PickRow(label: "Text size", value: style.size, choices: [("small", "Small"), ("medium", "Medium"), ("large", "Large")]) { on in model.changeLyricsLook { $0.size = on } }
            Switched(label: "Shimmer", note: "White light that moves across the words", on: style.shimmer) { on in model.changeLyricsLook { $0.shimmer = on } }
            Switched(label: "Falling sparks", note: "Small dots that fall from the words", on: style.sparks) { on in model.changeLyricsLook { $0.sparks = on } }
        }
    }
}

struct SettingsScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                SheetTop(title: "Settings") { nav.settings = false }.padding(.horizontal, -side).padding(.bottom, -14)
                SetGroup("Account") {
                    HStack { RowText(label: model.username.map { "Account · \($0)" } ?? "Account"); SmallPill(text: model.username == nil ? "Log in" : "Manage") { nav.sheet = .account }.accessibilityIdentifier("account") }.frame(minHeight: 54)
                    GoRow(label: "Wrapped", note: "Your year in eras and artists") { nav.openWrapped() }.accessibilityIdentifier("open-wrapped")
                    Switched(label: "Separate playlists per tracker", on: model.separate) { model.setFlag("trackerSeparateData", $0) }
                }
                SetGroup("Look") { GoRow(label: "Customize", note: "Themes, colors, song titles and your own buttons") { nav.customize = "main" }.accessibilityIdentifier("customize") }
                SetGroup("Listening") {
                    GoRow(label: "Sound", note: "Equalizer, mastering and one loudness for all songs") { nav.sheet = .sound }.accessibilityIdentifier("sound")
                    GoRow(label: "Downloads and storage", note: model.downloads.items.isEmpty ? "Songs to play without a connection" : "\(count(model.downloads.items.count, "song")), \(size(model.downloads.bytes))") { nav.showDownloads() }.accessibilityIdentifier("downloads-row")
                }
                SetGroup("What shows up") {
                    Switched(label: "Hide snippets", note: "Short clips never play or appear", on: model.rules.hideSnippets) { model.setFlag("trackerHideSnippets", $0) }
                    Switched(label: "Hide partial", note: "Songs with parts missing", on: model.rules.hidePartial) { model.setFlag("trackerHidePartial", $0) }
                    Switched(label: "Hide released songs", note: "Leaves out older versions of songs that are on streaming", on: model.rules.hideReleased) { model.setFlag("trackerHideReleased", $0) }
                    Switched(label: "Show unavailable", note: "List songs that have no file, greyed out", on: model.rules.showUnavailable) { model.setFlag("trackerShowUnavailable", $0) }
                    Switched(label: "Emoji in titles", on: !model.titles.hideEmoji) { model.setFlag("trackerHideEmoji", !$0) }
                }
                LyricsLookSettings()
                SetGroup("Tracker") {
                    PickRow(label: "Open on start", value: model.firstTracker, choices: model.artists.map { ($0.key, $0.name) }) { key in if let one = model.artists.first(where: { $0.key == key }) { model.startWith(one) } }
                    GoRow(label: "Copy link to this tracker") { copy(model.trackerLink); model.say("Tracker link copied") }
                    GoRow(label: "Reload tracker") { nav.settings = false; Task { await model.refresh() } }
                    if let credits = model.artist?.credits, !credits.isEmpty { VStack(alignment: .leading, spacing: 3) { Text("Maintained by:").font(.system(size: 12)).foregroundStyle(look.dim); Text(credits).font(.system(size: 14)) }.frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 13) }
                }
                LastFmSettings()
                SetGroup("Help") { GoRow(label: "Report a problem", note: "Wrong lyrics, songs that won't play") { nav.sheet = .report(model.current) }.accessibilityIdentifier("report") }
                if model.donate != nil {
                    Button { nav.askDonate { openURL($0) } } label: {
                        HStack(spacing: 12) {
                            Icon("heart", 22).foregroundStyle(Ask.pink)
                            VStack(alignment: .leading, spacing: 2) { Text("Help keep the site up").font(.system(size: 15, weight: .bold)); Text("Free, no ads. Hosting is paid out of pocket.").font(.system(size: 12)).foregroundStyle(look.soft58) }
                            Spacer(minLength: 0)
                        }.padding(14).background(Ask.pink.opacity(0.09), in: .rect(cornerRadius: 14))
                    }.buttonStyle(Press())
                }
                Text("Tracker Player \(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")").font(.system(size: 12)).foregroundStyle(look.dim).padding(.leading, 4)
            }.upTo(620).padding(.horizontal, side).padding(.bottom, 24).frame(maxWidth: .infinity, alignment: .leading)
        }.accessibilityIdentifier("settings").task { await model.askAboutDonations() }
    }
}
