import Core
import Foundation
import MediaPlayer
import Network
import Observation
import SwiftUI

struct TrackerTab: Identifiable, Hashable { let key, name: String; var gid = ""; var id: String { key } }
struct Artist: Identifiable, Hashable {
    let key, name, theme, accent, credits: String, sections: [TrackerTab]
    var sheetId = ""
    var id: String { key }
    var custom: Bool { !sheetId.isEmpty }
    /** The same tabs as the site: "All" in front when there is a Released one. */
    var tabs: [TrackerTab] { sections.contains { $0.key == "released" } ? [TrackerTab(key: "all", name: "All")] + sections : sections }
    var sectionList: [JSON] { sections.map { ["key": $0.key, "name": $0.name, "gid": $0.gid] } }
    var query: String {
        if !custom { return "artist=\(encode(key))" }
        let sheet = Data(jsonText(["name": name, "sheetId": sheetId, "sections": sectionList] as JSON).utf8).base64EncodedString()
        return "artist=\(encode(key))&custom=" + sheet.replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }
    init(key: String, name: String, theme: String = "green", accent: String = "", credits: String = "", sections: [TrackerTab], sheetId: String = "") {
        self.key = key; self.name = name; self.theme = theme; self.accent = accent; self.credits = credits; self.sections = sections; self.sheetId = sheetId
    }
    init(_ it: JSON) {
        self.init(key: it.text("key"), name: it.text("name"), theme: it.text("theme").isEmpty ? "green" : it.text("theme"), accent: it.text("accent"), credits: it.text("credits"),
                  sections: (it["sections"] as? [JSON] ?? []).map { TrackerTab(key: $0.text("key"), name: $0.text("name"), gid: $0.text("gid")) }, sheetId: it.text("sheetId"))
    }
}
/** The same list as the site's server-blocked.js. */
private func blockedTracker(_ name: String, _ sheetId: String) -> Bool {
    sheetId == "16JZhKfPIpxjmGvvmgE8fV8H5LWLMFFvV5yvy6UZJccI" || name.range(of: "(nine|9)[^A-Za-z0-9_]*vicious", options: [.regularExpression, .caseInsensitive]) != nil
}

struct Playlist: Identifiable {
    let raw: JSON, id, name: String, songs: [Song]
    init(_ raw: JSON) { self.raw = raw; id = raw.text("id"); name = raw.text("name"); songs = (raw["songs"] as? [JSON] ?? []).map(Song.init) }
}
struct Toast {
    let id = UUID()
    let text: String
    var action: String?
    var run: () -> Void = {}
}
struct LyricsLook: Equatable { var cover = true, size = "medium", shimmer = true, sparks = true }

private func away<T: Sendable>(_ work: @escaping @Sendable () -> T) async -> T { await Task.detached(priority: .userInitiated) { work() }.value }

@MainActor @Observable final class AppModel {
    @ObservationIgnored let site = Site()
    @ObservationIgnored let store = Store()
    @ObservationIgnored private(set) lazy var lastFm = LastFm(site: site, store: store)

    // ---- trackers ----
    private var official: [Artist] = []
    private(set) var artists: [Artist] = []
    private(set) var artist: Artist?
    private(set) var section = "unreleased"
    private(set) var photos: [String: String] = [:]
    private(set) var songs: [Song] = []
    private(set) var visible: [Song] = []
    private(set) var eras: [Era] = []
    private(set) var index = SearchIndex([])
    private(set) var indexTurn = 0
    private(set) var playableCount = 0
    private(set) var loading = true
    private(set) var problem: String?
    private(set) var covers: [String: Covers] = [:]
    private(set) var moving: [String: Links] = [:]
    private(set) var firstTracker = "yeat"

    // ---- settings ----
    private(set) var rules = ShowRules()
    private(set) var titles = TitleRules()
    private(set) var separate = false
    private(set) var playlists: [Playlist] = []
    private(set) var username: String?
    var lyricsLook = LyricsLook() { didSet { store["trackerLyricsLook"] = jsonText(["cover": lyricsLook.cover, "size": lyricsLook.size, "shimmer": lyricsLook.shimmer, "sparks": lyricsLook.sparks] as JSON) } }

    /** What the listener picks. It belongs to the design that follows an account. */
    func changeLyricsLook(_ change: (inout LyricsLook) -> Void) { change(&lyricsLook); design.edit { _ in } }
    /** What the account says. */
    func follow(_ new: DesignLyrics) { lyricsLook = LyricsLook(cover: new.cover ?? lyricsLook.cover, size: new.size ?? lyricsLook.size, shimmer: new.shimmer ?? lyricsLook.shimmer, sparks: new.sparks ?? lyricsLook.sparks) }
    var hasLyricsLook: Bool { store["trackerLyricsLook"] != nil }
    var designLyrics: DesignLyrics { DesignLyrics(cover: lyricsLook.cover, size: lyricsLook.size, shimmer: lyricsLook.shimmer, sparks: lyricsLook.sparks) }

    // ---- playing ----
    @ObservationIgnored private let queue = PlayQueue()
    @ObservationIgnored private(set) var sound: Sound!
    private(set) var current: Song?
    private(set) var upNext: [PlayQueue.Item] = []
    private(set) var shuffle = true
    /** The same song over and over. Next still moves on, and then that song loops. */
    private(set) var looping = false
    private(set) var source = ""
    /** The line over the player. */
    var playingFrom: String { place ?? "Playing from \(sectionName)" }
    private var place: String?
    private var sectionName: String { artist?.tabs.first { $0.key == section }?.name ?? "Tracker" }
    private(set) var mixing: [String] = []
    private(set) var mixStatus = ""
    private(set) var playing = false
    private(set) var waiting = false
    private(set) var seconds = 0.0
    private(set) var history: [Song] = []
    var toast: Toast?
    @ObservationIgnored private(set) lazy var lyrics = LyricsModel(self)
    @ObservationIgnored private(set) lazy var downloads = Downloads(self)
    @ObservationIgnored private(set) lazy var edits = Edits(self)
    /** Stays on this device: another one has other speakers. */
    var tone = SoundSettings() { didSet { sound.tone = tone; store["trackerSound"] = tone.text } }
    /** Every song follows the one that plays now. False when too little of it was heard. */
    func followSound() -> Bool {
        guard let song = current, let look = sound.looks.of(song) ?? sound.look, look[0] > -50, look[7] >= 20 else { say("Play the song you like for 20 seconds first."); return false }
        tone.other = look.map(Double.init); tone.otherName = songHeading(song, titles); tone.style = SoundSettings.example; tone.master = true
        return true
    }

    @ObservationIgnored private var loadTask: Task<Void, Never>?
    @ObservationIgnored private var movedOn = false
    @ObservationIgnored private var failures = 0

    /** Goes up each time the connection comes back, so what failed is tried again. */
    private(set) var online = 0
    @ObservationIgnored private let line = NWPathMonitor()
    private(set) var offline = false
    private func watchLine() {
        line.pathUpdateHandler = { path in
            let there = path.status == .satisfied
            Task { @MainActor in
                let was = self.offline
                self.offline = !there
                if there == was { self.queue.hereChanged(); self.queueChanged(); self.downloads.run() }
                if there && was { self.online += 1; self.edits.tryAgain(); await self.refreshArtists(); self.load(); if let artist = self.artist { self.loadCovers(artist) } }
            }
        }
        line.start(queue: .main)
    }

    /** Only for a computer; a phone has its own buttons. */
    var volume = 1.0 { didSet { if volume > 0 { loud = volume }; sound.player.volume = Float(volume); store["trackerVolume"] = String(volume) } }
    @ObservationIgnored private var loud = 1.0
    func toggleMute() { volume = volume > 0 ? 0 : loud }

    init() {
        watchLine()
        sound = Sound(next: { [weak self] in self?.next() }, previous: { [weak self] in self?.previous() })
        sound.ended = { [weak self] in self?.songEnded($0) }
        sound.failed = { [weak self] in self?.songFailed() }
        sound.changed = { [weak self] in self?.soundChanged() }
        sound.here = { [weak self] in self?.edits.file($0) ?? self?.downloads.file($0) }
        tone = SoundSettings(store["trackerSound"])
        queue.here = { [weak self] song in self.map { !$0.offline || $0.downloads.items.isEmpty || $0.downloads.has(song) } ?? true }
        queue.play = { [weak self] in self?.start($0) }
        queue.history = { [weak self] in self?.history ?? [] }
        #if os(macOS)
        bringOldPlaylists(into: store)
        #endif
        store.onChange = { [weak self] in self?.syncSoon() }
        readSettings()
        if let saved = parseJSON(store["trackerLyricsLook"]) as? JSON {
            func on(_ key: String) -> Bool { saved[key] as? Bool ?? true }
            lyricsLook = LyricsLook(cover: on("cover"), size: saved.text("size").isEmpty ? "medium" : saved.text("size"), shimmer: on("shimmer"), sparks: on("sparks"))
        }
        section = store["app.section"] ?? "unreleased"
        #if os(macOS)
        if let saved = store["trackerVolume"].flatMap(Double.init) { volume = min(max(saved, 0), 1) }
        #endif
        Task {
            if let text = await site.saved("/artists") { useArtists(text) }
            Task { await refreshArtists() }
            Task { let text = store["trackerRecentlyPlayed"]; history = await away { Song.list(text) } }
            Task { await login() }
            downloads.run()
            #if os(macOS)
            Task {
                while true {
                    try? await Task.sleep(for: .seconds(20))
                    if let new = await newerVersion() { say("Version \(new.name) is out.", "Download") { NSWorkspace.shared.open(new.download) } }
                    try? await Task.sleep(for: .seconds(6 * 60 * 60))
                }
            }
            #endif
            await countListening()
        }
    }

    func say(_ text: String, _ action: String? = nil, run: @escaping () -> Void = {}) { toast = Toast(text: text, action: action, run: run) }
    private func list(_ key: String) -> [JSON] { parseJSON(store[key]) as? [JSON] ?? [] }
    private func names(_ key: String) -> [String] { parseJSON(store[key]) as? [String] ?? [] }

    // MARK: settings

    private func readSettings() {
        rules = ShowRules(hideSnippets: store.flag("trackerHideSnippets"), hidePartial: store.flag("trackerHidePartial"), showUnavailable: store.flag("trackerShowUnavailable"), hideReleased: store.flag("trackerHideReleased"))
        let parts = parseJSON(store["trackerTitleParts"]) as? JSON ?? [:]
        titles = TitleRules(on: Dictionary(uniqueKeysWithValues: titleParts.map { ($0.id, parts[$0.id] as? Bool ?? $0.on) }), hideEmoji: store.flag("trackerHideEmoji"))
        eraSort = EraSort(rawValue: store["trackerEraSort"] ?? "") ?? .tracker
        if queue.eraSort != eraSort { queue.sortEra(eraSort) }
        separate = store.flag("trackerSeparateData")
        firstTracker = store["trackerDefaultArtist"] ?? "yeat"
        readPlaylists()
        arrange()
    }
    func setFlag(_ key: String, _ on: Bool) {
        store[key] = on ? "1" : "0"
        let before = rules
        readSettings()
        if rules != before { sortOut(songs) }
    }
    func setTitlePart(_ id: String, _ on: Bool) {
        var parts: JSON = titles.on
        parts.merge(parseJSON(store["trackerTitleParts"]) as? JSON ?? [:]) { $1 }
        parts[id] = on
        store["trackerTitleParts"] = jsonText(parts)
        readSettings()
    }

    // MARK: trackers

    private func useArtists(_ text: String) {
        guard let found = (parseJSON(text) as? JSON)?["artists"] as? [JSON], !found.isEmpty else { return }
        official = found.map(Artist.init)
        arrange()
        if artist == nil {
            let wanted = store["app.artist"] ?? firstTracker
            if let first = artists.first(where: { $0.key == wanted }) ?? artists.first { open(first, section) }
        }
    }
    private func refreshArtists() async {
        do {
            if let text = try await site.newer("/artists", keep: { $0.contains("\"artists\"") }) { useArtists(text) }
            usePhotos(await site.saved("/artist-pics"))
            usePhotos(try await site.newer("/artist-pics"))
        } catch { if official.isEmpty { loading = false; problem = "Can't reach the tracker site. Check your connection." } }
    }
    private func usePhotos(_ text: String?) { if let found = (parseJSON(text) as? JSON)?["photos"] as? JSON { photos = found.compactMapValues { $0 as? String } } }

    private var customTrackers: [Artist] { list("trackerCustomArtists").map(Artist.init).filter { $0.key.range(of: "^c_[a-z0-9]{4,24}$", options: .regularExpression) != nil && $0.custom && !$0.sections.isEmpty && !blockedTracker($0.name, $0.sheetId) } }
    var hiddenCount: Int { artists.isEmpty ? 0 : names("trackerHiddenArtists").count }

    private func arrange() {
        if official.isEmpty { return }
        let hidden = Set(names("trackerHiddenArtists"))
        var all = official.filter { !hidden.contains($0.key) } + customTrackers
        if all.isEmpty { all = [official[0]] }
        let order = Dictionary(names("trackerArtistOrder").enumerated().map { ($1, $0) }) { first, _ in first }
        artists = all.enumerated().sorted { (order[$0.element.key] ?? .max, $0.offset) < (order[$1.element.key] ?? .max, $1.offset) }.map(\.element)
        if let open = artist { if let same = artists.first(where: { $0.key == open.key }) { artist = same } else { self.open(artists[0]) } }
    }
    func moveArtists(_ from: IndexSet, _ to: Int) {
        var keys = artists.map(\.key)
        keys.move(fromOffsets: from, toOffset: to)
        store["trackerArtistOrder"] = jsonText(keys)
        arrange()
    }
    func resetOrder() { store["trackerArtistOrder"] = "[]"; arrange(); say("Tracker order reset") }
    func removeArtist(_ gone: Artist) {
        if artists.count < 2 { return say("Keep at least one tracker in the list.") }
        if gone.custom { store["trackerCustomArtists"] = jsonText(list("trackerCustomArtists").filter { $0.text("key") != gone.key }) }
        else { store["trackerHiddenArtists"] = jsonText(names("trackerHiddenArtists").filter { $0 != gone.key } + [gone.key]) }
        arrange()
    }
    func showRemoved() { store["trackerHiddenArtists"] = "[]"; arrange(); say("Removed trackers are back") }
    func startWith(_ one: Artist) { store["trackerDefaultArtist"] = one.key; firstTracker = one.key; say("\(one.name) opens first from now on") }

    /** Nil when the tracker was added, otherwise what is wrong with it. */
    func addTracker(name: String, link: String, tabs: [(name: String, link: String)], key: String?) async -> String? {
        func find(_ pattern: String, _ text: String) -> String? { text.firstMatch(of: try! Regex(pattern, as: (Substring, Substring).self)).map { String($0.output.1) } }
        func sheet(_ text: String) -> String? { find("/spreadsheets/d/([A-Za-z0-9_-]{20,100})", text) ?? find("^([A-Za-z0-9_-]{20,100})$", text.trimmingCharacters(in: .whitespaces)) }
        func gid(_ text: String) -> String? { find("[#&?]gid=([0-9]{1,12})", text) }
        let name = name.trimmingCharacters(in: .whitespaces)
        if name.isEmpty { return "Give the tracker a name." }
        guard let sheetId = sheet(link) else { return "That doesn't look like a Google Sheets link." }
        if blockedTracker(name, sheetId) { return "This tracker can't be added to Tracker Player." }
        var sections: [TrackerTab] = []
        for (i, tab) in tabs.filter({ !$0.link.trimmingCharacters(in: .whitespaces).isEmpty }).enumerated() {
            let title = tab.name.trimmingCharacters(in: .whitespaces).isEmpty ? "Tab \(i + 1)" : tab.name.trimmingCharacters(in: .whitespaces)
            if let other = sheet(tab.link), other != sheetId { return "\"\(title)\" links to a different sheet." }
            guard let id = gid(tab.link) else { return "The link for \"\(title)\" needs the gid= part. Open that tab in Google Sheets and copy the address again." }
            var short = String(title.lowercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.prefix(40))
            if short.isEmpty { short = "tab\(i + 1)" }
            while sections.contains(where: { $0.key == short }) { short += "x" }
            sections.append(TrackerTab(key: short, name: title, gid: id))
        }
        if sections.isEmpty {
            guard let id = gid(link) else { return "Add at least one tab link." }
            sections = [TrackerTab(key: "unreleased", name: "Unreleased", gid: id)]
        }
        let added = Artist(key: key ?? "c_" + UUID().uuidString.lowercased().replacingOccurrences(of: "-", with: "").prefix(10), name: name, sections: sections, sheetId: sheetId)
        let reply = await site.send("/songs?\(added.query)&section=\(encode(sections[0].key))")
        guard reply.ok, let found = parseJSON(reply.text) as? [Any] else { return "Couldn't open that sheet. Make sure it's shared as \"Anyone with the link\"." }
        if found.isEmpty { return "Couldn't find songs in \"\(sections[0].name)\". Make sure the sheet is shared as \"Anyone with the link\" and the tab link is right." }
        store["trackerCustomArtists"] = jsonText(list("trackerCustomArtists").filter { $0.text("key") != added.key } + [["key": added.key, "name": name, "sheetId": sheetId, "sections": added.sectionList]])
        arrange()
        open(added, sections[0].key)
        return nil
    }

    func open(_ next: Artist, _ tab: String = "unreleased") {
        let same = artist?.key == next.key
        artist = next
        section = (next.tabs.first { $0.key == tab } ?? next.sections.first { $0.key == "unreleased" } ?? next.sections.first)?.key ?? "unreleased"
        store["app.artist"] = next.key
        store["app.section"] = section
        if !same { pickedEras = [] }
        if !same, separate { readPlaylists() }
        songs = []; visible = []; eras = []
        queue.leaveEra()
        load()
        loadCovers(next)
    }

    func load() {
        loadTask?.cancel()
        loading = true
        problem = nil
        guard let from = artist else { loadTask = Task { await refreshArtists() }; return }
        let path = "/songs?\(from.query)&section=\(encode(section))"
        loadTask = Task {
            if songs.isEmpty, let text = await site.saved(path) { let found = await away { Song.list(text) }; if !Task.isCancelled { sortOut(found) } }
            do {
                if let text = try await site.newer(path, keep: { $0.hasPrefix("[") }) { let found = await away { Song.list(text) }; if !Task.isCancelled { sortOut(found) } }
            } catch {
                if Task.isCancelled { return }
                if songs.isEmpty { problem = "Couldn't load \(from.name). Check your connection." } else { say("Showing the saved list. \(from.name) can't be refreshed right now.") }
            }
            if !Task.isCancelled { loading = false }
        }
    }
    func refresh() async { load(); await loadTask?.value }

    @ObservationIgnored private var sorting = 0
    private func sortOut(_ list: [Song]) {
        songs = list
        edits.learn(list)
        sorting += 1
        let rule = rules, turn = sorting
        Task {
            let (shown, found) = await away { let shown = rule.visible(list); return (shown, erasOf(shown)) }
            if turn != sorting { return }
            visible = shown
            eras = found
            playableCount = shown.count(where: rule.playable)
            queue.setSongs(list, rule)
            queueChanged()
            let ready = await away { SearchIndex(shown) }
            if turn == sorting { index = ready; indexTurn += 1 }
        }
    }

    // MARK: covers

    @ObservationIgnored private var loadingCovers: Set<String> = []
    func loadCovers(_ from: Artist) {
        guard loadingCovers.insert(from.key).inserted else { return }
        Task {
            defer { loadingCovers.remove(from.key) }
            let own = from.key == "yeat" ? "/cover-links.json" : "/cover-links-\(from.key).json", path = "/covers?\(from.query)"
            var hand = Links()
            var found = Links()
            @MainActor func useHand(_ text: String?) { if let text, let all = parseJSON(text) as? JSON { hand = Links(all["covers"] ?? all, writtenIn: text) } }
            @MainActor @discardableResult func use(_ text: String?) -> JSON? {
                guard let text, let all = parseJSON(text) as? JSON else { return nil }
                found = Links(all["covers"], writtenIn: text)
                covers[from.key] = Covers(found: found, hand: hand)
                showArt()
                return all
            }
            if !from.custom { useHand(await site.saved(own)) }
            use(await site.saved(path))
            Task { let reply = await site.send("/animated-covers?\(from.query)"); if reply.ok { moving[from.key] = Links(reply.json["covers"], writtenIn: reply.text) } }
            if !from.custom, let text = try? await site.newer(own, keep: { $0.hasPrefix("{") }) { useHand(text); covers[from.key] = Covers(found: found, hand: hand); showArt() }
            // the site reads some covers out of the sheet after the first question: ask again until it has them
            for attempt in 1...20 {
                guard let text = try? await site.newer(path, keep: { !$0.contains("\"pending\":true") }), use(text)?["pending"] as? Bool == true else { break }
                try? await Task.sleep(for: .milliseconds(min(1500 * attempt, 6000)))
            }
        }
    }
    func coverFor(_ era: String, _ song: Song?, owner: String? = nil) -> String {
        let found = covers[owner ?? song.flatMap { $0.artist.isEmpty ? nil : $0.artist } ?? artist?.key ?? ""]?.of(era, song) ?? ""
        return found.isEmpty ? song.map(downloads.coverUrl) ?? "" : found
    }
    func movingFor(_ era: String, _ owner: String?) -> String { moving[owner.flatMap { $0.isEmpty ? nil : $0 } ?? artist?.key ?? ""].map { movingCover($0, era) } ?? "" }
    func artistOf(_ song: Song) -> String { song.artistName.isEmpty ? artist?.name ?? "" : song.artistName }

    private func owner(_ song: Song) -> (Artist, String)? {
        guard let owner = artists.first(where: { $0.key == song.artist }) ?? artist else { return nil }
        return (owner, owner.sections.first { $0.name == song.section }?.key ?? "unreleased")
    }
    var trackerLink: String { "\(Site.home)/?artist=\(encode(artist?.key ?? ""))" }
    func link(_ song: Song) -> String {
        guard let (owner, section) = owner(song) else { return Site.home }
        let id = (song.pillowsId.isEmpty ? song.originalLink : song.pillowsId).firstMatch(of: #/[a-fA-F0-9]{32}/#).map { String($0.output) }
        return "\(Site.home)/?artist=\(encode(owner.key))" + (section == "unreleased" ? "" : "&section=\(encode(section))") + (id.map { "&id=\($0)" } ?? "") + "&song=\(encode(stripEmoji(song.name)))"
    }
    func openTracker(of song: Song) {
        if let (owner, section) = owner(song), owner.key != artist?.key || !eras.contains(where: { $0.name == song.era }) { open(owner, section) }
    }

    // MARK: the site's notices and donations

    private(set) var donate: String?
    private(set) var donateText = ""
    func askAboutDonations() async {
        let reply = await site.send("/donate-config")
        guard reply.ok, reply.json.text("url").hasPrefix("https://") else { return }
        let cost = (reply.json["monthlyCost"] as? NSNumber)?.doubleValue ?? 0, raised = (reply.json["raised"] as? NSNumber)?.doubleValue ?? 0
        donateText = cost > 0
            ? "This site is free with no ads. Keeping it online costs about $\(cost.formatted()) a month, which I pay myself. If you get use out of it and want to chip in, it all goes to hosting.\n\nThis month: $\(raised.formatted()) of $\(cost.formatted())"
            : "This site is free with no ads, and hosting is free right now. If you get use out of it and want to chip in, it helps cover costs if that ever changes."
        donate = reply.json.text("url")
    }

    enum Notice: String { case start = "trackerDisclaimerNextSession", released = "trackerReleasedNextSession" }
    private func number(_ key: String) -> Int { Int(store[key] ?? "") ?? 0 }
    func countStart() { store["trackerSessionCount"] = String(number("trackerSessionCount") + 1) }
    func wants(_ notice: Notice) -> Bool { (notice == .start || artist?.sections.contains { $0.key == "released" } == true) && number("trackerSessionCount") >= number(notice.rawValue) }
    /** "Don't show this again" keeps a notice away for a number of starts, as on the site. */
    func seen(_ notice: Notice, hide: Bool) { store[notice.rawValue] = hide ? String(number("trackerSessionCount") + (notice == .start ? 10 : 50)) : nil }

    // MARK: playing

    private func start(_ song: Song) {
        tellListened(done: seconds > 0 && lastAt > seconds - 3)
        current = song
        seconds = Double(trackSeconds(song.length))
        askLength(song)
        freshPlay(song)
        if movedOn { movedOn = false } else { sound.play(song) }
        if let owner = artists.first(where: { $0.key == song.artist }), covers[owner.key] == nil { loadCovers(owner) }
        lyrics.songChanged(song)
        queueChanged()
        showOnLockScreen(song)
        edits.learn([song])
        edits.make()
    }
    /** The song's exact length, from the site: Apple's player only guesses it for Ogg files, often half a minute off. 0 when it is not known. */
    @ObservationIgnored private var exact = 0.0
    private func askLength(_ song: Song) {
        exact = 0
        guard edits.of(song) == nil, let id = song.link.wholeMatch(of: #/\/stream\/([0-9a-fA-F]{32})/#)?.1 else { return } // an edit is a file of its own
        Task {
            let long = (await site.send("/song-length/\(id)").json["seconds"] as? NSNumber)?.doubleValue ?? 0
            if long > 0, current?.key == song.key, edits.of(song) == nil { exact = long; soundChanged() }
        }
    }
    private func freshPlay(_ song: Song) {
        play = nil; told = 0
        listened = 0; counted = false; lastAt = 0
        lastFm.started(song)
    }
    private func queueChanged() {
        upNext = queue.items
        shuffle = queue.shuffle
        if queue.mix.isEmpty { mixing = [] }
        source = queue.playlist?.name ?? (mixing.isEmpty ? queue.era ?? sectionName : "Mix")
        place = queue.playlist.map { "Playing from \($0.name)" } ?? (mixing.isEmpty ? queue.era.map { "\(sectionName) · \($0)" } : "Playing from your mix")
        if current != nil { sound.follow(looping ? current : queue.upNext) }
    }
    private func change(_ run: (PlayQueue) -> Void) { run(queue); queueChanged() }

    private func songEnded(_ alreadyOn: Bool) {
        remember()
        failures = 0
        if looping, let song = current {
            tellListened(done: true)
            freshPlay(song)
            if !alreadyOn { sound.play(song) }
            return queueChanged()
        }
        movedOn = alreadyOn
        queue.next()
        movedOn = false
        queueChanged()
    }
    private func songFailed() {
        guard let failed = current else { return }
        failures += 1
        if failures > 10 { sound.pause(); return say("Songs won't load right now. Try again in a moment.", "Retry") { [weak self] in self?.failures = 0; self?.sound.resume() } }
        say("\(songHeading(failed, titles)) couldn't be loaded, so it was skipped.")
        queue.next()
        queue.forgetLast()
        queueChanged()
    }
    private func soundChanged() {
        if playing != sound.wanted { playing = sound.wanted }
        if waiting != sound.waiting { waiting = sound.waiting }
        let long = exact > 0 ? exact : sound.length
        if long > 0, seconds != long { seconds = long }
        if playing, !waiting { failures = 0 }
        tellLockScreen()
    }

    /** After an edit: the song that plays goes on at the same place, `at` in its file. */
    func editChanged(at: Double?) {
        if let at, let song = current {
            let edit = edits.of(song), start = edit?.fromFile(at) ?? at
            askLength(song)
            sound.swap(song, at: edit.map { start >= $0.plays - 1 } == true ? 0 : start)
        }
        queueChanged()
    }
    /** Where the song is in its own file, which is what lyrics are timed for. */
    var filePosition: Double { edits.of(current)?.toFile(position) ?? position }
    var fileSeconds: Double { edits.of(current)?.length ?? seconds }
    func seekInFile(_ to: Double) { seek(edits.of(current)?.fromFile(to) ?? to) }

    var position: Double { sound.position }
    func seek(_ to: Double) { sound.seek(min(max(to, 0), max(seconds - 0.2, 0))) }
    func playPause() { if current == nil { playAll(nil, shuffle) } else if playing { sound.pause() } else { sound.resume() } }
    func next() { if !queue.next() { say("Nothing else here can be played.") }; queueChanged() }
    func previous() { if position > 3 || !queue.previous() { seek(0) }; queueChanged() }

    func playAll(_ era: String?, _ shuffled: Bool) { change { $0.playAll(era.map { [$0] } ?? [], shuffle: shuffled) } }
    /** The eras ticked on the Eras page, until the app is closed or another tracker opens. */
    var pickedEras: Set<String> = []
    private(set) var eraSort = EraSort.tracker
    func sortEra(_ how: EraSort) { store["trackerEraSort"] = how.rawValue; eraSort = how; queue.sortEra(how); queueChanged() }
    func shufflePicked() { change { $0.playAll(eras.map(\.name).filter(pickedEras.contains), shuffle: true) } }
    /** Whether a song can be had now. Says so when it can't. */
    private func reach(_ song: Song) -> Bool {
        if !offline || downloads.items.isEmpty || downloads.has(song) { return true }
        say("No connection, and this song isn't downloaded.")
        return false
    }
    func play(_ song: Song, inEra era: String) { if reach(song) { change { $0.playFromEra(era, song) } } }
    func play(_ song: Song) { if reach(song) { change { $0.playSong(song) } } }
    func play(_ list: Playlist, from song: Song?, shuffled: Bool? = nil) { if song.map(reach) ?? true { change { $0.playPlaylist(list.id, list.name, list.songs, from: song, shuffled: shuffled) } } }
    func toggleShuffle() {
        let order = playlists.first { $0.id == queue.playlist?.id }?.songs ?? (queue.playlist?.id == "downloads" ? downloads.items.map(\.song) : [])
        change { $0.setShuffle(!shuffle, order: order) }
        say(shuffle ? "Shuffle on" : "Shuffle off, playing in order")
    }
    func toggleLoop() {
        looping.toggle()
        queueChanged()
        say(looping ? "Looping this song" : "Loop off")
    }
    func playNext(_ song: Song) { change { $0.add(song, next: true) }; say("\(songHeading(song, titles)) plays next") }
    func addToQueue(_ song: Song) { change { $0.add(song) }; say("Added to the queue") }
    func playAt(_ index: Int) { change { $0.playAt(index) } }
    func removeAt(_ index: Int) {
        guard upNext.indices.contains(index) else { return }
        let item = upNext[index]
        change { $0.remove(index) }
        say("Removed \(songHeading(item.song, titles))", "Undo") { [weak self] in self?.change { $0.restore(item, at: index) } }
    }
    func moveInQueue(_ from: Int, _ to: Int) { change { $0.move(from, to) } }
    func clearManual() { change { $0.clearManual() } }

    var mixPicked: Set<String> { Set(names("trackerMixArtists")) }
    func startMix(_ keys: Set<String>) {
        let picked = artists.filter { keys.contains($0.key) }, site = site
        store["trackerMixArtists"] = jsonText(picked.map(\.key))
        mixStatus = "Loading trackers…"
        Task {
            var pool: [[Song]?] = []
            for start in stride(from: 0, to: picked.count, by: 4) { // four at a time
                pool += await withTaskGroup(of: (Int, [Song]?).self) { group in
                    for i in start..<min(start + 4, picked.count) {
                        let path = "/songs?\(picked[i].query)&section=all"
                        group.addTask {
                            let fresh = try? await site.newer(path, keep: { $0.hasPrefix("[") })
                            var text = fresh ?? nil
                            if text == nil { text = await site.saved(path) }
                            return (i, text.map(Song.list))
                        }
                    }
                    return await group.reduce(into: [(Int, [Song]?)]()) { $0.append($1) }.sorted { $0.0 < $1.0 }.map(\.1)
                }
            }
            let failed = pool.filter { $0 == nil }.count, all = pool.compactMap { $0 }.flatMap { $0 }
            guard all.contains(where: rules.playable) else { mixStatus = failed > 0 ? "Could not load those trackers." : "Nothing playable in that selection."; return }
            mixing = picked.map(\.name)
            change { $0.startMix(all) }
            mixStatus = "Playing \(queue.mix.count) songs from \(picked.count) \(picked.count == 1 ? "tracker" : "trackers")" + (failed > 0 ? ", \(failed) could not load" : "")
        }
    }
    func stopMix() { mixing = []; mixStatus = ""; change { $0.stopMix() } }

    private func remember() {
        guard let song = current else { return }
        var raw = song.raw
        raw["playedAt"] = Int(Date().timeIntervalSince1970 * 1000)
        saveHistory(Array(([Song(raw)] + history.filter { $0 != song }).prefix(100)))
    }
    func saveHistory(_ list: [Song]) { history = list; store["trackerRecentlyPlayed"] = jsonText(list.map(\.raw)) }

    @ObservationIgnored private var listened = 0.0
    @ObservationIgnored private var counted = false
    @ObservationIgnored private var lastAt = 0.0
    /** A play counts for the leaderboards after 30 seconds of real listening. */
    private func countListening() async {
        while true {
            try? await Task.sleep(for: .seconds(1))
            guard playing, !waiting, let song = current else { continue }
            let step = position - lastAt
            lastAt = position
            if step > 0, step < 3 { listened += step }
            lastFm.tick(at: lastAt, of: seconds)
            if counted, listened - Double(told) >= 60 { tellListened(done: false) }
            if counted || listened < 30 || username == nil { continue }
            counted = true
            told = Int(listened)
            let play: JSON = ["artist": song.artist, "era": song.era, "song": song.key, "listened": told]
            self.play = Task { await site.send("/api/plays", play).json["play"] as? Int }
        }
    }
    /** The number the site gave the counted play, and the seconds it knows of. */
    @ObservationIgnored private var play: Task<Int?, Never>?
    @ObservationIgnored private var told = 0
    /** Tells the site how long a counted play went on, for the minutes in Wrapped. */
    private func tellListened(done: Bool) {
        guard let play, done || Int(listened) != told else { return }
        told = Int(listened)
        let heard = told
        Task { if let number = await play.value { _ = await site.send("/api/plays/heard", ["play": number, "seconds": heard, "done": done]) } }
    }

    // MARK: lock screen

    private func showOnLockScreen(_ song: Song) {
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [MPMediaItemPropertyTitle: songHeading(song, titles), MPMediaItemPropertyArtist: artistOf(song), MPMediaItemPropertyAlbumTitle: song.era]
        tellLockScreen()
        art = ""
        showArt()
    }
    @ObservationIgnored private var art = ""
    /** Called again when the covers arrive after the song has started. A small copy is handed over: some covers are 8000 pixels wide. */
    private func showArt() {
        guard let song = current else { return }
        let url = coverFor(song.era, song)
        if url.isEmpty || url == art { return }
        art = url
        Task {
            for wait in [1, 3, 9, 0] {
                let picture = try? await Pictures.shared.load(url, 600)
                guard current == song, art == url else { return }
                if let picture { MPNowPlayingInfoCenter.default().nowPlayingInfo?[MPMediaItemPropertyArtwork] = lockScreenArt(picture); return }
                try? await Task.sleep(for: .seconds(wait))
            }
        }
    }
    private func tellLockScreen() {
        let center = MPNowPlayingInfoCenter.default()
        guard current != nil, var info = center.nowPlayingInfo else { return }
        info[MPMediaItemPropertyPlaybackDuration] = seconds
        info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = position
        info[MPNowPlayingInfoPropertyPlaybackRate] = playing && !waiting ? 1.0 : 0.0
        center.nowPlayingInfo = info
        center.playbackState = playing ? .playing : .paused
        #if os(macOS)
        tellDiscord()
        #endif
    }
    #if os(macOS)
    @ObservationIgnored private let discord = Discord()
    @ObservationIgnored private var toldDiscord = ("", 0.0)
    private func tellDiscord() {
        guard let song = current, playing else { toldDiscord = ("", 0); return discord.show(nil) }
        let start = Date().timeIntervalSince1970 - position, now = "\(song.key) \(Int(seconds))"
        if waiting || now == toldDiscord.0 && abs(start - toldDiscord.1) < 2 { return }
        toldDiscord = (now, start)
        // trackers people add themselves are private: only the site's own ones get links
        let own = artists.first { $0.key == song.artist }, open = own?.custom == false
        var page = link(song)
        if page.count > 256, page.contains("&id=") { page = page.replacingOccurrences(of: "&song=.*$", with: "", options: .regularExpression) }
        discord.show(Discord.activity(title: songHeading(song, titles), artist: artistOf(song), era: song.era, cover: Site.address(coverFor(song.era, song))?.absoluteString ?? "", page: open ? page : "", tracker: open ? song.trackerCellLink : "", start: start, length: seconds))
    }
    #endif

    // MARK: playlists

    private var playlistKey: String { separate && artist != nil && artist?.key != "yeat" ? "trackerPlaylists:\(artist!.key)" : "trackerPlaylists" }
    private func readPlaylists() { playlists = list(playlistKey).map(Playlist.init).filter { !$0.id.isEmpty } }
    private func savePlaylists(_ list: [JSON]) { store[playlistKey] = jsonText(list); readPlaylists() }
    private func edit(_ id: String, _ change: (inout JSON) -> Void) { savePlaylists(playlists.map { var raw = $0.raw; if $0.id == id { change(&raw) }; return raw }) }

    @discardableResult func makePlaylist(_ name: String, _ songs: [Song] = []) -> String {
        let now = Int(Date().timeIntervalSince1970 * 1000), id = "pl_\(String(now, radix: 36))_\(UUID().uuidString.lowercased().prefix(5))"
        savePlaylists([["id": id, "name": name, "createdAt": now, "songs": songs.map(\.raw)]] + playlists.map(\.raw))
        return id
    }
    func rename(_ list: Playlist, _ name: String) { edit(list.id) { $0["name"] = name } }
    func delete(_ list: Playlist) {
        let before = playlists.map(\.raw)
        savePlaylists(before.filter { $0.text("id") != list.id })
        say("Deleted \(list.name)", "Undo") { [weak self] in self?.savePlaylists(before) }
    }
    func add(_ song: Song, to list: Playlist) {
        if list.songs.contains(song) { return say("Already in \(list.name)") }
        edit(list.id) { $0["songs"] = (list.songs + [song]).map(\.raw) }
        say("Added to \(list.name)")
    }
    func remove(_ song: Song, from list: Playlist) {
        edit(list.id) { $0["songs"] = list.songs.filter { $0 != song }.map(\.raw) }
        say("Removed from \(list.name)", "Undo") { [weak self] in self?.edit(list.id) { $0["songs"] = list.songs.map(\.raw) } }
    }

    /** A code for a friend, or what went wrong. */
    func share(_ list: Playlist) async -> (code: String, text: String)? {
        if list.songs.isEmpty { say("Add some songs before sharing."); return nil }
        say("Making a code for \(list.name)...")
        let reply = await site.send("/api/share", ["playlist": ["name": list.name, "songs": list.songs.map(\.raw)] as JSON]), code = reply.json.text("code")
        guard reply.ok, !code.isEmpty else { say(reply.error); return nil }
        copy(code); toast = nil
        return (code, "Send this code to a friend. In their Library they choose \"Got a playlist code from a friend?\" and enter it, and \"\(list.name)\" is added to their playlists. It works for \(reply.json.text("expiresInDays")) days. (Copied to your clipboard.)")
    }
    func getShared(_ typed: String) async -> String {
        let code = typed.uppercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber) }
        if code.count != 6 { return "That code should be six characters." }
        let reply = await site.send("/api/share/\(encode(code))")
        if reply.status == 404 { return "That code doesn't exist or has expired." }
        guard let shared = reply.json["playlist"] as? JSON else { return reply.error }
        let name = shared.text("name").isEmpty ? "Shared playlist" : String(shared.text("name").prefix(100)), taken = Set(playlists.map { $0.name.lowercased() })
        var free = name
        var n = 2
        while taken.contains(free.lowercased()) { free = "\(name) (\(n))"; n += 1 }
        makePlaylist(free, Playlist(shared).songs)
        return "Added \"\(free)\" to your playlists"
    }
    // MARK: account

    private func login() async {
        if !site.hasSession { return }
        let reply = await site.send("/api/me")
        username = reply.ok ? reply.json["username"] as? String : store["app.username"]
        if reply.ok { store["app.username"] = username; if username != nil { remember(reply.json); await sync(); await design.follow(); await edits.sync() } }
    }
    /** The number too: a name can be deleted and taken again. */
    private func remember(_ me: JSON) { store["app.account"] = "\(me.text("id")) \(me.text("username"))" }
    /** Who is logged in, as the design's sync knows them. */
    func account() async -> String? {
        if username != nil, store["app.account"] == nil {
            let reply = await site.send("/api/me")
            if reply.ok, reply.json.text("username") == username { remember(reply.json) }
        }
        return username == nil ? nil : store["app.account"]
    }
    /** Nil when it worked. */
    func enter(_ name: String, _ password: String, create: Bool) async -> String? {
        let reply = await site.send(create ? "/api/auth/register" : "/api/auth/login", ["username": name.trimmingCharacters(in: .whitespaces), "password": password])
        if !reply.ok { return reply.error }
        username = reply.json.text("username")
        store["app.username"] = username
        remember(reply.json)
        defer { Task { await design.follow(); await edits.sync() } }
        if !(await sync(first: true)) { say("Logged in, but your playlists couldn't be fetched yet. They come when the connection is back.") }
        return nil
    }
    private func forgetAccount() { username = nil; store["app.username"] = nil; store["app.joined"] = nil; store["app.account"] = nil }
    func logOut() async { design.save(); await sync(); await design.follow(); await edits.sync(); _ = await site.send("/api/auth/logout", method: "POST"); forgetAccount() }
    func changePassword(_ now: String, _ next: String) async -> String? { let reply = await site.send("/api/me/password", ["current": now, "next": next]); return reply.ok ? nil : reply.error }
    /** Sends a problem to the people behind the app; nil when it arrived. */
    func report(_ text: String, contact: String, song: Song?) async -> String? {
        #if os(iOS)
        let device = "iPhone app", system = "iOS"
        #else
        let device = "Mac app", system = "macOS"
        #endif
        let version = ProcessInfo.processInfo.operatingSystemVersion
        var body: JSON = ["text": text, "contact": contact, "app": "\(device) \(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""), \(system) \(version.majorVersion).\(version.minorVersion)"]
        if let song {
            var about: JSON = ["name": song.name, "artist": artistOf(song), "era": song.era, "section": song.section, "link": song.link]
            if song == current { about["at"] = position }
            body["song"] = about
        }
        let reply = await site.send("/api/reports", body)
        return reply.ok ? nil : reply.error
    }
    func deleteAccount(_ password: String) async -> String? {
        let reply = await site.send("/api/me/delete", ["password": password])
        if reply.ok { forgetAccount() }
        return reply.ok ? nil : reply.error
    }

    @ObservationIgnored private var syncTask: Task<Void, Never>?
    @ObservationIgnored private var syncing: Task<Bool, Never>?
    private func syncSoon() {
        if username == nil { return }
        syncTask?.cancel()
        syncTask = Task { try? await Task.sleep(for: .milliseconds(1200)); if !Task.isCancelled { await sync() } }
    }
    func comeBack() { edits.cameBack(); if username != nil { Task { await sync(); await design.follow() } } }

    /** One at a time, each after the one before it. */
    @discardableResult func sync(first: Bool = false) async -> Bool {
        let before = syncing
        let mine = Task { _ = await before?.value; return await syncNow(first) }
        syncing = mine
        return await mine.value
    }
    /**
     The account's data is saved as one piece, so this always reads it first and puts only this device's own changes on top.
     Nothing is ever sent when reading failed.
     */
    private func syncNow(_ first: Bool) async -> Bool {
        guard let name = username else { return false }
        let reply = await site.send("/api/me/data")
        if reply.status == 401 { username = nil; store["app.username"] = nil; return false }
        guard reply.ok, let data = reply.json["data"] as? JSON else { return false }
        let empty = (reply.json["updated"] as? NSNumber)?.doubleValue ?? 0 == 0 // nothing saved there yet: this device's copy is the one to keep
        let seen = store.unsent, account = data.compactMapValues { $0 as? String }
        let result = Saved.combine(account: account, device: store.synced, unsent: Set(seen.keys), first: first || empty || store["app.joined"] != name, agreed: store.agreed)
        if result != account { guard await site.send("/api/me/data", ["data": result], method: "PUT").ok else { return false } }
        store.replaceSynced(result, seen: seen)
        store.sent(seen)
        store["app.joined"] = name
        let before = rules
        readSettings()
        if rules != before { sortOut(songs) }
        return true
    }
}
