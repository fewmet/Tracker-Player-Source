import Core
import OSLog
import SwiftUI

@MainActor let model = AppModel()
private let started = Date()

@main struct TrackerPlayerApp: App {
    init() { _ = started }
    var body: some Scene {
        #if os(macOS)
        Window("Tracker Player", id: "main") { Root().frame(minWidth: 380, minHeight: 560) }
            .defaultSize(width: 1280, height: 800)
            .commands {
                CommandMenu("Playback") {
                    Button(model.playing ? "Pause" : "Play") { model.playPause() }.keyboardShortcut("p")
                    Button("Next Song") { model.next() }.keyboardShortcut(.rightArrow)
                    Button("Previous Song") { model.previous() }.keyboardShortcut(.leftArrow)
                    Button(model.shuffle ? "Turn Shuffle Off" : "Turn Shuffle On") { model.toggleShuffle() }
                    Button(model.looping ? "Turn Loop Off" : "Turn Loop On") { model.toggleLoop() }
                }
            }
        #else
        WindowGroup { Root() }
        #endif
    }
}

enum Tab: String, CaseIterable {
    case eras = "Eras", search = "Search", mix = "Mix", board = "Leaderboard", library = "Library"
    var icon: String { switch self { case .eras: "eras"; case .search: "search"; case .mix: "shuffle"; case .board: "trophy"; case .library: "library" } }
}
enum Sheet: Identifiable {
    case artists, account, look, info(Song), addTo(Song), tracker(Artist?), menu(Song, Playlist?), report(Song?), sound
    var id: String { "\(self)".prefix(60) + "" }
}

/** Where the listener is. */
@MainActor @Observable final class Nav {
    var tab = Tab.eras
    /** On a phone the player is the home page, and a tab opens as a sheet over it. */
    var open = false
    var settings = false { didSet { if settings { customize = nil } } }
    /** The page of Customize that lies over the settings. */
    var customize: String?
    var era: [String] = []
    var playlist: [String] = []
    /** Whether the window is wide enough for the site's page for computers. */
    var desk = false
    /** The song menu over the player bar. */
    var menu = false
    var lyrics = false
    var queue = false
    var sheet: Sheet?
    /** The small window in the middle of the page. */
    var ask: Ask?
    /** The two notices of the site, one after the other. */
    func showNotices() {
        model.countStart()
        if model.wants(.start) {
            ask = Ask(icon: "notice", title: "Heads up", text: "Released songs on all platforms or SoundCloud/YouTube etc. are not available unless the OG file or OG version is available.", tick: true, button: "Continue", cancel: false) { [self] in model.seen(.start, hide: $0 == "yes"); releasedNotice() }
        } else { releasedNotice() }
    }
    func releasedNotice() {
        if ask != nil || !model.wants(.released) || toldReleased { return }
        toldReleased = true
        ask = Ask(icon: "notice", title: "About the Released tab", text: "Released songs won't always play. Plenty of them are only listed on Spotify, Apple Music or SoundCloud, and those can't be played here — only songs with a direct file behind them will. Ones that can't be played are hidden unless you turn on \"Show unavailable\" in Settings.", tick: true, button: "Continue", cancel: false) { model.seen(.released, hide: $0 == "yes") }
    }
    @ObservationIgnored private var toldReleased = false
    /** The song that is open in the editor. */
    var editing: Song?
    /** The year that Wrapped is showing, as the site sent it. */
    var wrapped: String?
    @ObservationIgnored private var fetching = false
    func openWrapped() {
        if model.username == nil { sheet = .account; model.say("Log in to see your Wrapped"); return }
        if fetching { return }
        fetching = true
        Task {
            let reply = await model.site.send("/api/me/wrapped?zone=" + encode(TimeZone.current.identifier))
            fetching = false
            if reply.ok { sheet = nil; wrapped = reply.text } else { model.say(reply.error) }
        }
    }
    @ObservationIgnored private var toldWrapped = false
    /** Says once a year that Wrapped is there. The site knows who was told already, on any device. */
    func wrappedNotice() async {
        if model.username == nil || toldWrapped { return }
        let reply = await model.site.send("/api/me/wrapped/status")
        guard reply.ok, reply.json["show"] as? Bool == true, let year = reply.json["year"] as? Int else { return }
        while ask != nil || sheet != nil || wrapped != nil { do { try await Task.sleep(for: .seconds(1)) } catch { return } }
        toldWrapped = true
        ask = Ask(title: "Your \(year) Wrapped is here", text: "Your top eras and artists, and where you rank. You can always find it in Settings.", button: "See it", no: "Not now") { [self] _ in openWrapped() }
        Task { _ = await model.site.send("/api/me/wrapped/seen", ["year": year]) }
    }
    func newPlaylist(_ song: Song? = nil) {
        sheet = nil
        ask = Ask(title: "New Playlist", text: model.username == nil ? "Playlists are saved in this app. Deleting the app will delete them. Log in (Settings › Account) to keep them safe and have them on every device." : "", value: "", button: "Create") { name in
            let id = model.makePlaylist(name, song.map { [$0] } ?? [])
            if song != nil { model.say("Added to \(name)") } else { if self.desk { self.showTabs(); self.tab = .library }; self.playlist = [id] }
        }
    }
    func askDonate(_ go: @escaping (URL) -> Void) {
        guard let address = model.donate, let url = URL(string: address) else { return }
        ask = Ask(icon: "heart", title: "Help keep the site up", text: model.donateText, button: "Donate", pink: true, no: "Not now") { _ in go(url) }
    }
    /** Hides everything that lies over the tabs. */
    func showTabs() { menu = false; lyrics = false; queue = false; settings = false; sheet = nil; open = true }
    /** Back to the player. */
    func home() { open = false; lyrics = false; queue = false; settings = false }
    var covered: Bool { open || lyrics || queue || settings }
    func showDownloads() { tab = .library; playlist = [LibraryScreen.downloads]; showTabs() }
    func show(_ song: Song) { model.openTracker(of: song); tab = .eras; era = [song.era]; showTabs() }
}

private struct Root: View {
    @State private var nav = Nav()
    @State private var opened: Set<Tab> = [.eras]
    #if os(macOS)
    @State private var keys: Any?
    #endif
    @Environment(\.scenePhase) private var phase
    var body: some View {
        let look = Palette.now()
        GeometryReader { window in
            let desk = window.size.width >= 900
            Group { if desk { DeskFrame(opened: opened, window: window.size) } else { PhoneFrame(opened: opened) } }
                .blur(radius: nav.ask != nil ? 8 : desk && nav.sheet != nil ? 4 : 0)
                .overlay { if desk, let sheet = nav.sheet { DeskWindow(sheet: sheet, window: window.size).id(sheet.id).transition(.opacity) } }.animation(.easeOut(duration: 0.18), value: nav.sheet == nil)
                .onChange(of: desk, initial: true) { nav.desk = desk }
        }
        .overlay { PencilLayer() }
        .overlayPreferenceValue(Spots.self) { spots in if design.pencils != nil { Pencils(spots: spots) } }
        .overlay { if let slot = design.editing { ButtonEditor(slot: slot) } }
        .overlay { if let ask = nav.ask { AskBox(ask: ask) { nav.ask = nil }.transition(.opacity) } }.animation(.easeOut(duration: 0.18), value: nav.ask == nil)
        .overlay { if let year = nav.wrapped { WrappedScreen(year: year) { nav.wrapped = nil }.transition(.opacity) } }.animation(.easeOut(duration: 0.18), value: nav.wrapped == nil)
        // in the window, though nobody sees it: outside of one the system puts a page to sleep
        .background { if let job = model.edits.making { EditorPage(key: job.one.key, link: job.one.link, making: job).id(job.turn).frame(width: 1, height: 1).opacity(0.02).allowsHitTesting(false).accessibilityHidden(true) } }
        .overlay { if let song = nav.editing { EditorScreen(song: song) { nav.editing = nil }.transition(.opacity) } }.animation(.easeOut(duration: 0.18), value: nav.editing == nil)
        .task(id: model.username) { await nav.wrappedNotice() }
        .background(look.bg.ignoresSafeArea())
        .foregroundStyle(look.text).font(.text).tint(look.accent)
        .sheet(item: Binding(get: { nav.desk ? nil : nav.sheet }, set: { nav.sheet = $0 })) { sheet in SheetView(sheet: sheet).environment(nav).environment(\.look, look).tint(look.accent).foregroundStyle(look.text).font(.text).fontDesign(design.fontDesign).fontWidth(design.fontWidth).preferredColorScheme(.dark) }
        .fontDesign(design.fontDesign).fontWidth(design.fontWidth)
        .environment(nav).environment(\.look, look)
        .preferredColorScheme(.dark)
        .onAppear {
            nav.showNotices()
            #if os(macOS)
            if keys == nil { keys = listenToKeys(nav) }
            #endif
        }.onChange(of: model.artist?.key) { nav.releasedNotice() }
        .onChange(of: nav.tab) { opened.insert(nav.tab) }
        .onChange(of: phase) { if phase == .active { model.comeBack() } else { design.save() }; if phase == .background { model.edits.wentAway() } }
        .onChange(of: model.eras.isEmpty) {
            Logger(subsystem: "app.trackerplayer", category: "start").log("songs on screen after \(Int(Date().timeIntervalSince(started) * 1000), privacy: .public) ms")
        }
    }
}

/** The site's phone page: the player, sheets over it, a small player on those sheets, and the tabs. */
private struct PhoneFrame: View {
    let opened: Set<Tab>
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let small = nav.covered && model.current != nil, room: CGFloat = small ? 68 : 0
        VStack(spacing: 0) {
            ZStack(alignment: .bottom) {
                PlayerScreen().accessibilityHidden(nav.covered)
                ForEach(Tab.allCases.filter { opened.contains($0) || nav.open && $0 == nav.tab }, id: \.self) { tab in
                    Slide(open: nav.open && tab == nav.tab, room: room) { nav.open = false } content: {
                        switch tab { case .eras: ErasScreen(); case .search: SearchScreen(); case .mix: MixScreen(); case .board: BoardScreen(); case .library: LibraryScreen() }
                    }.environment(\.shown, nav.open && tab == nav.tab && !nav.lyrics && !nav.queue && !nav.settings)
                }
                Slide(open: nav.settings, room: room) { nav.settings = false } content: { if nav.settings { if nav.customize == nil { SettingsScreen() } else { CustomizeScreen() } } }
                Slide(open: nav.queue, room: room) { nav.queue = false } content: { if nav.queue { QueueScreen() } }
                Slide(open: nav.lyrics, room: room) { nav.lyrics = false } content: { if nav.lyrics { LyricsScreen() } }
                if small { SmallPlayer().padding(.horizontal, 8).padding(.bottom, 6).transition(.move(edge: .bottom).combined(with: .opacity)) }
                Messages().padding(.bottom, small ? 78 : 16)
            }.animation(.easeOut(duration: 0.2), value: small)
            TabBar()
        }.background { Ambient(url: model.current.map { model.coverFor($0.era, $0) } ?? "") }
    }
}

private struct SmallPlayer: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        if let song = model.current {
            HStack(spacing: 0) {
                Button { nav.home() } label: {
                    HStack(spacing: 10) {
                        Cover(era: song.era, url: model.coverFor(song.era, song), size: 42, moving: model.movingFor(song.era, song.artist), corner: 7).id(song.key)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(songHeading(song, model.titles)).font(.system(size: 14, weight: .semibold)).tracking(-0.2).lineLimit(1)
                            Text(song.era).font(.system(size: 12.5)).foregroundStyle(look.soft58).lineLimit(1)
                        }
                        Spacer(minLength: 0)
                    }.padding(.leading, 7).frame(height: 56)
                }.buttonStyle(Press()).accessibilityHint("Opens the player").accessibilityIdentifier("mini")
                Button { model.playPause() } label: { PlayFace(size: 40, drawing: 24, small: true).frame(width: 44, height: 44) }.buttonStyle(Press()).accessibilityLabel(model.playing ? "Pause" : "Play")
                Button { model.next() } label: { Icon("next_song", 24).frame(width: 44, height: 44) }.buttonStyle(Press()).accessibilityLabel("Next song").padding(.trailing, 6)
            }
            .overlay(alignment: .bottom) {
                TimelineView(.periodic(from: .now, by: 0.5)) { _ in
                    // read here and not inside GeometryReader: SwiftUI skips that when nothing it was given has changed, and the bar stands still
                    let part = min(model.position / max(model.seconds, 1), 1)
                    GeometryReader { box in ZStack(alignment: .leading) { Capsule().fill(.white.opacity(0.12)); Capsule().fill(look.text).frame(width: box.size.width * part) } }.frame(height: 2)
                }.padding(.horizontal, 12).padding(.bottom, 1).accessibilityHidden(true)
            }
            .background(look.dialog.opacity(0.92), in: .rect(cornerRadius: 14)).overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(look.hair, lineWidth: 1).allowsHitTesting(false) }
            .shadow(color: .black.opacity(0.45), radius: 15, y: 10)
        }
    }
}
private struct ShownKey: EnvironmentKey { static let defaultValue = true }
extension EnvironmentValues { var shown: Bool { get { self[ShownKey.self] } set { self[ShownKey.self] = newValue } } }

private struct TabBar: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        HStack(spacing: 0) {
            ForEach(Tab.allCases, id: \.self) { tab in
                Button { pick(tab, nav) } label: {
                    VStack(spacing: 3) { Icon(tab.icon, 23, slot: tab == .mix ? "mix" : nil, off: !(nav.open && nav.tab == tab)); Text(tab.rawValue).font(.system(size: 10.5, weight: .semibold)).tracking(0.1).lineLimit(1) }
                        .foregroundStyle(nav.open && nav.tab == tab ? look.accent : look.dim).frame(maxWidth: .infinity, minHeight: 57)
                }.buttonStyle(Press()).accessibilityAddTraits(nav.open && nav.tab == tab ? .isSelected : [])
            }
        }.overlay(alignment: .top) { Rectangle().fill(look.hair).frame(height: 1) }.background { Rectangle().fill(.ultraThinMaterial).overlay(look.chrome.opacity(0.82)).ignoresSafeArea() }
    }
}
@MainActor func pick(_ tab: Tab, _ nav: Nav) {
    nav.lyrics = false; nav.queue = false; nav.settings = false
    nav.menu = false
    let again = nav.tab == tab && nav.open || nav.desk
    nav.open = true
    if again { if tab == .eras { nav.era = [] }; if tab == .library { nav.playlist = [] } }
    nav.tab = tab
}

struct Messages: View {
    @Environment(\.look) private var look
    var body: some View {
        ZStack {
            if let toast = model.toast {
                HStack(spacing: 12) {
                    Text(toast.text).font(.system(size: 13.5, weight: .semibold)).foregroundStyle(look.text).padding(.vertical, 10)
                    if let action = toast.action { Button { model.toast = nil; toast.run() } label: { Text(action).font(.system(size: 13.5, weight: .bold)).foregroundStyle(look.accent).frame(minHeight: 44).contentShape(.rect) }.buttonStyle(Press()) }
                }
                .padding(.horizontal, 16).background(look.raised.opacity(0.96), in: .rect(cornerRadius: 14)).overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(look.line) }.shadow(color: .black.opacity(0.5), radius: 17, y: 12).frame(maxWidth: 400).padding(.horizontal, 16).transition(.opacity).accessibilityIdentifier("message")
                .task(id: toast.id) {
                    try? await Task.sleep(for: .seconds(toast.action == nil ? 3 : 6))
                    if model.toast?.id == toast.id { model.toast = nil }
                }
            }
        }.animation(.easeOut(duration: 0.12), value: model.toast?.id)
    }
}
