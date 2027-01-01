import Core
import SwiftUI

// The site's page for wide windows: the sidebar, one page in the middle, and the player along the bottom. Sizes are the site's (site-look/look.txt).

private struct DeskKey: EnvironmentKey { static let defaultValue = false }
private struct SideKey: EnvironmentKey { static let defaultValue: CGFloat = 21 }
extension EnvironmentValues {
    /** Whether this is a page in a wide window. */
    var desk: Bool { get { self[DeskKey.self] } set { self[DeskKey.self] = newValue } }
    /** The room left and right of what a page holds. */
    var side: CGFloat { get { self[SideKey.self] } set { self[SideKey.self] = newValue } }
}

private struct UpTo: ViewModifier {
    let wide: CGFloat
    @Environment(\.desk) private var desk
    func body(content: Content) -> some View { content.frame(maxWidth: desk ? wide : .infinity, alignment: .leading) }
}
private struct HoverGround: ViewModifier {
    let color: Color, corner: CGFloat, always: Bool
    @Environment(\.desk) private var desk
    @State private var over = false
    func body(content: Content) -> some View { content.background(over && (desk || always) ? color : .clear, in: .rect(cornerRadius: corner)).onHover { over = $0 } }
}
extension View {
    /** No wider than this in a wide window. */
    func upTo(_ wide: CGFloat) -> some View { modifier(UpTo(wide: wide)) }
    /** Lights up under the mouse. */
    func hoverGround(_ color: Color = .white.opacity(0.05), _ corner: CGFloat = 6, always: Bool = false) -> some View { modifier(HoverGround(color: color, corner: corner, always: always)) }
}

struct DeskFrame: View {
    let opened: Set<Tab>, window: CGSize
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let over = nav.lyrics || nav.queue || nav.settings, wide = window.width - 236
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                SideBar()
                ZStack {
                    ForEach(Tab.allCases.filter { opened.contains($0) || $0 == nav.tab }, id: \.self) { tab in
                        let on = tab == nav.tab && !over
                        Group { switch tab { case .eras: ErasScreen(); case .search: SearchScreen(); case .mix: MixScreen(); case .board: BoardScreen(); case .library: LibraryScreen() } }
                            .environment(\.shown, on)
                            .offset(x: on ? 0 : 10_000) // out of reach of VoiceOver too, which finds it when it is only see-through
                            .opacity(on ? 1 : 0).allowsHitTesting(on).accessibilityHidden(!on)
                    }
                    if nav.lyrics { LyricsScreen().environment(\.side, max(36, (wide - (model.lyricsLook.cover ? 1480 : 1100)) / 2)) }
                    else if nav.queue { QueueScreen() }
                    else if nav.settings { if nav.customize == nil { SettingsScreen() } else { CustomizeScreen() } }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top).clipped()
                .environment(\.desk, true).environment(\.side, max(36, (wide - 1100) / 2))
                .overlay(alignment: .bottom) { Messages().padding(.bottom, 16) }
            }
            .overlay { if nav.menu { Color.clear.contentShape(.rect).onTapGesture { nav.menu = false } } }
            PlayerBar(wide: window.width).zIndex(1)
        }
        .background { Ambient(url: model.current.map { model.coverFor($0.era, $0) } ?? "", strength: 0.3) }
    }
}

private struct NavBtn: View {
    let text: String, icon: String
    var slot: String?
    let on: Bool, run: () -> Void
    @State private var over = false
    @Environment(\.look) private var look
    var body: some View {
        Button(action: run) {
            HStack(spacing: 11) { Icon(icon, 18, slot: slot, off: !on); Text(text).font(.system(size: 14, weight: .medium)).tracking(-0.2).lineLimit(1); Spacer(minLength: 0) }
                .foregroundStyle(on ? look.bright : over ? look.text : look.soft58).padding(.horizontal, 10).frame(height: 35)
                .background(on ? look.soft : over ? .white.opacity(0.06) : .clear, in: .rect(cornerRadius: 8)).contentShape(.rect)
        }.buttonStyle(Press()).onHover { over = $0 }.accessibilityAddTraits(on ? .isSelected : [])
    }
}

private struct SideBar: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.openURL) private var openURL
    var body: some View {
        let over = nav.lyrics || nav.queue || nav.settings, recent = nav.playlist.last == LibraryScreen.recent
        func on(_ tab: Tab) -> Bool { nav.tab == tab && !over }
        return GeometryReader { box in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Button { nav.sheet = .artists } label: {
                        HStack(spacing: 9) {
                            Cover(era: model.artist?.name ?? "", url: model.photos[model.artist?.key ?? ""] ?? "", size: 22, corner: 11).id(model.artist?.key)
                            Text(model.artist?.name ?? "Tracker Player").font(.system(size: 15, weight: .bold)).tracking(-0.3).lineLimit(1)
                            Icon("pick", 11).foregroundStyle(look.soft58)
                        }.padding(.horizontal, 10).frame(height: 38).hoverGround(.white.opacity(0.06), 8, always: true)
                    }.buttonStyle(Press()).help("Switch tracker").accessibilityHint("Choose a tracker").accessibilityIdentifier("artist").padding(.bottom, 12)
                    VStack(spacing: 1) {
                        NavBtn(text: "Eras", icon: "eras", on: on(.eras)) { pick(.eras, nav) }
                        NavBtn(text: "Search", icon: "search", on: on(.search)) { pick(.search, nav) }
                        NavBtn(text: "Mix", icon: "shuffle", slot: "mix", on: on(.mix)) { pick(.mix, nav) }
                        NavBtn(text: "Recently played", icon: "recent", on: on(.library) && recent) { pick(.library, nav); nav.playlist = [LibraryScreen.recent] }
                        NavBtn(text: "Downloads", icon: "get_app", on: on(.library) && nav.playlist.last == LibraryScreen.downloads) { pick(.library, nav); nav.playlist = [LibraryScreen.downloads] }
                        NavBtn(text: "Leaderboards", icon: "trophy", on: on(.board)) { pick(.board, nav) }
                    }
                    HStack {
                        Button { pick(.library, nav) } label: { Text("PLAYLISTS").font(.system(size: 10.5, weight: .heavy)).tracking(0.9).foregroundStyle(on(.library) && nav.playlist.isEmpty ? look.text : look.dim).frame(height: 26).contentShape(.rect) }.buttonStyle(Press()).accessibilityLabel("Playlists")
                        Spacer()
                        Button { nav.newPlaylist() } label: { Icon("plus", 15).foregroundStyle(look.dim).frame(width: 26, height: 26).hoverGround(.white.opacity(0.07), 7, always: true) }.buttonStyle(Press()).help("New playlist").accessibilityLabel("New playlist")
                    }.padding(.leading, 10).padding(.trailing, 4).padding(.top, 20).padding(.bottom, 8)
                    VStack(spacing: 1) {
                        if model.playlists.isEmpty { Text("No playlists yet").font(.system(size: 14, weight: .medium)).tracking(-0.2).foregroundStyle(look.dim).padding(.horizontal, 10).frame(maxWidth: .infinity, minHeight: 35, alignment: .leading) }
                        ForEach(model.playlists) { list in NavBtn(text: list.name, icon: "note", on: on(.library) && nav.playlist.last == list.id) { pick(.library, nav); nav.playlist = [list.id] } }
                    }
                    Spacer(minLength: 16)
                    VStack(spacing: 4) {
                        if model.donate != nil {
                            Button { nav.askDonate { openURL($0) } } label: {
                                HStack(spacing: 11) { Icon("heart", 18).foregroundStyle(Ask.pink); Text("Help keep the site up").font(.system(size: 13, weight: .semibold)); Spacer(minLength: 0) }.padding(.horizontal, 10).frame(height: 36).background(Ask.pink.opacity(0.08), in: .rect(cornerRadius: 10)).contentShape(.rect)
                            }.buttonStyle(Press()).help("Server costs are paid out of pocket")
                        }
                        NavBtn(text: "Settings", icon: "settings", on: nav.settings && !nav.lyrics && !nav.queue) { nav.lyrics = false; nav.queue = false; nav.settings = true }.accessibilityIdentifier("settings-button")
                    }
                }.padding(.horizontal, 12).padding(.top, 16).padding(.bottom, 14).frame(minHeight: box.size.height, alignment: .top)
            }.scrollIndicators(.never)
        }
        .frame(width: 235).background(.black.opacity(0.22)).overlay(alignment: .trailing) { Rectangle().fill(look.hair).frame(width: 1).offset(x: 1) }.padding(.trailing, 1)
        .task { await model.askAboutDonations() }
    }
}

private struct BarBtn: View {
    let icon: String, label: String
    var drawing: CGFloat = 18, slot: String?, on = false, dot = false
    let run: () -> Void
    @State private var over = false
    @Environment(\.look) private var look
    var body: some View {
        Button(action: run) {
            Icon(icon, drawing).foregroundStyle(on ? look.accent : over ? look.text : look.soft58).frame(width: 36, height: 36).grounded(slot ?? icon, .clear, in: .circle)
                .overlay(alignment: .bottom) { if dot { Circle().fill(look.accent).frame(width: 4, height: 4) } }.contentShape(.rect)
        }.buttonStyle(Press()).onHover { over = $0 }.help(label).accessibilityLabel(label).accessibilityAddTraits(on ? .isSelected : [])
    }
}

private struct PlayerBar: View {
    let wide: CGFloat
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        // the site's three columns, 1 to 1.4 to 1
        let room = wide - 88, edge = max(200, room / 3.4), middle = max(360, room - edge * 2)
        HStack(spacing: 24) {
            now.frame(width: edge, alignment: .leading)
            VStack(spacing: 4) {
                HStack(spacing: 14) {
                    BarBtn(icon: "shuffle", label: model.shuffle ? "Shuffle is on" : "Shuffle is off", on: model.shuffle, dot: model.shuffle) { model.toggleShuffle() }
                    BarBtn(icon: "back_song", label: "Previous song", drawing: 19, slot: "previous") { model.previous() }
                    Button { model.playPause() } label: { PlayFace(size: 38, drawing: 20) }.buttonStyle(Press()).accessibilityLabel(model.playing ? "Pause" : "Play").accessibilityIdentifier("play")
                    BarBtn(icon: "next_song", label: "Next song", drawing: 19, slot: "next") { model.next() }
                    BarBtn(icon: "loop", label: model.looping ? "Loop is on" : "Loop is off", on: model.looping, dot: model.looping) { model.toggleLoop() }.accessibilityIdentifier("loop")
                }
                SeekBar(slim: true)
            }.frame(maxWidth: 620).frame(width: middle)
            HStack(spacing: 6) {
                HStack(spacing: 2) {
                    BarBtn(icon: "lyrics", label: "Lyrics", on: nav.lyrics) { nav.queue = false; nav.lyrics = true }.accessibilityIdentifier("lyrics")
                    BarBtn(icon: "queue", label: "Up next", on: nav.queue && !nav.lyrics) { nav.lyrics = false; nav.queue = true }
                }
                #if os(macOS)
                VolumeRow()
                #endif
            }.frame(width: edge, alignment: .trailing)
        }
        .padding(.horizontal, 20).frame(width: wide, height: 87).padding(.top, 1)
        .background { Rectangle().fill(.ultraThinMaterial).overlay(look.chrome.opacity(0.86)) }
        .overlay(alignment: .top) { Rectangle().fill(look.hair).frame(height: 1) }
    }
    private var now: some View {
        let song = model.current
        return HStack(spacing: 12) {
            Button { if let song { nav.show(song) } } label: {
                Group {
                    if let song { Cover(era: song.era, url: model.coverFor(song.era, song), size: 56, moving: model.movingFor(song.era, song.artist), corner: 6).id(song.key) }
                    else { RoundedRectangle(cornerRadius: 6).fill(.white.opacity(0.06)).overlay { Text("No Cover Art").font(.system(size: 8, weight: .semibold)).foregroundStyle(look.dim).multilineTextAlignment(.center) }.frame(width: 56, height: 56) }
                }.shadow(color: .black.opacity(0.5), radius: 8, y: 6)
            }.buttonStyle(Press()).disabled(song == nil).accessibilityLabel("Go to era").accessibilityIdentifier("mini")
            VStack(alignment: .leading, spacing: 1) {
                Text(model.playingFrom.uppercased()).font(.system(size: 10, weight: .bold)).tracking(0.8).foregroundStyle(look.soft58).lineLimit(1)
                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(song.map { songHeading($0, model.titles) } ?? "Nothing playing").font(.system(size: 14.5, weight: .bold)).tracking(-0.2).lineLimit(1).accessibilityIdentifier("title")
                        if let song { Button { nav.show(song) } label: { Text(song.era).font(.system(size: 12.5, weight: .medium)).tracking(-0.1).foregroundStyle(look.accent).lineLimit(1) }.buttonStyle(Press()) }
                    }
                    RoundBtn(icon: "more", label: "More options", size: 30, drawing: 15, tint: nav.menu ? look.accent : nil, ground: nav.menu ? look.soft : look.surfaceHigh) { nav.menu.toggle() }.disabled(song == nil)
                        .overlay(alignment: .bottomLeading) { if nav.menu, let song { SongActions(song: song, bar: true).fixedSize().offset(y: -38).transition(.scale(scale: 0.86, anchor: .bottomLeading).combined(with: .opacity)) } }
                        .animation(.easeOut(duration: 0.16), value: nav.menu)
                }
            }
        }
    }
}

private struct VolumeRow: View {
    @Environment(\.look) private var look
    var body: some View {
        let muted = model.volume == 0
        HStack(spacing: 6) {
            Button { model.toggleMute() } label: {
                Group {
                    if muted, design.conf("muted") == nil, design.base("muted") == DesignBase("style", "default") { Drawn(slot: Design.shared.slot("muted"), base: DesignBase("style", "default"), ink: nil).frame(width: 18, height: 18) }
                    else { Icon("volume", 18, slot: muted ? "muted" : "volume") }
                }.foregroundStyle(look.dim).frame(width: 28, height: 36).contentShape(.rect)
            }.buttonStyle(Press()).help(muted ? "Unmute" : "Mute").accessibilityLabel(muted ? "Unmute" : "Mute")
            GeometryReader { box in
                // like the browser's own slider: the round grip never leaves the bar
                let run = max(box.size.width - 14, 1)
                ZStack(alignment: .leading) {
                    Capsule().fill(.white.opacity(0.16)).overlay(alignment: .leading) { Rectangle().fill(look.accent).frame(width: box.size.width * model.volume) }.clipShape(.capsule).frame(height: 7)
                    Circle().fill(.white).shadow(color: .black.opacity(0.5), radius: 2, y: 1).frame(width: 14, height: 14).offset(x: run * model.volume)
                }.frame(maxHeight: .infinity).contentShape(.rect)
                    .gesture(DragGesture(minimumDistance: 0).onChanged { model.volume = min(max(($0.location.x - 7) / run, 0), 1) })
            }.frame(height: 26).accessibilityElement().accessibilityLabel("Volume").accessibilityValue("\(Int(model.volume * 100)) %").accessibilityAdjustableAction { model.volume = min(max(model.volume + ($0 == .increment ? 0.1 : -0.1), 0), 1) }
        }.frame(width: 140)
    }
}

/** The site's windows over a wide page: most in the middle, the long ones standing on the bottom edge. */
struct DeskWindow: View {
    let sheet: Sheet, window: CGSize
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let low = if case .info = sheet { true } else { false }
        let (wide, tall): (CGFloat, CGFloat) = switch sheet { case .artists: (380, min(window.height - 64, 740)); case .info: (440, window.height * 0.92); case .menu: (360, window.height * 0.8); default: (400, window.height * 0.8) }
        let form = UnevenRoundedRectangle(topLeadingRadius: low ? 20 : 18, bottomLeadingRadius: low ? 0 : 18, bottomTrailingRadius: low ? 0 : 18, topTrailingRadius: low ? 20 : 18)
        ZStack(alignment: low ? .bottom : .center) {
            Color.black.opacity(0.55).ignoresSafeArea().contentShape(.rect).onTapGesture { nav.sheet = nil }.accessibilityHidden(true)
            SheetView(sheet: sheet).frame(width: wide).frame(maxHeight: tall).fixedSize(horizontal: true, vertical: false)
                .background(look.sheet).clipShape(form).overlay { form.strokeBorder(look.hair, lineWidth: 1).allowsHitTesting(false) }
                .environment(\.desk, false).environment(\.side, 21).environment(\.boxed, true)
        }.accessibilityAddTraits(.isModal)
    }
}
private struct BoxedKey: EnvironmentKey { static let defaultValue = false }
/** Whether this is in a window of a wide page, which is as tall as what it holds. */
extension EnvironmentValues { var boxed: Bool { get { self[BoxedKey.self] } set { self[BoxedKey.self] = newValue } } }

#if os(macOS)
/** The site's keys: space, the arrows, "/", S and M. */
@MainActor func listenToKeys(_ nav: Nav) -> Any? {
    NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
        MainActor.assumeIsolated {
            if NSApp.keyWindow?.firstResponder is NSText || !event.modifierFlags.isDisjoint(with: [.command, .control, .option]) || nav.ask != nil || nav.wrapped != nil || nav.editing != nil || design.pencils != nil || design.editing != nil { return event }
            let shift = event.modifierFlags.contains(.shift)
            switch event.keyCode {
            case 49: model.playPause()
            case 124: if shift { model.next() } else if model.current != nil { model.seek(model.position + 5) }
            case 123: if shift { model.previous() } else if model.current != nil { model.seek(model.position - 5) }
            case 53: if !nav.menu { return event }; nav.menu = false
            default:
                switch event.charactersIgnoringModifiers?.lowercased() {
                case "/": nav.sheet = nil; pick(.search, nav)
                case "s": model.toggleShuffle()
                case "m": model.toggleMute()
                default: return event
                }
            }
            return nil
        }
    }
}
#endif
