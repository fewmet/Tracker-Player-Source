import Core
import CryptoKit
import SwiftUI

/** Songs kept in the app for playing without a connection, each with its cover and its lyrics. The files are the site's own, untouched. */
@MainActor @Observable final class Downloads {
    struct Item: Identifiable { let song: Song, file: String, bytes: Int, at: Double, coverUrl: String; var id: String { song.key } }
    private(set) var items: [Item] = []
    private(set) var waiting: [Song] = []
    /** How much of the song that is coming in is there, 0...1. */
    private(set) var part = 0.0
    /** Everything in the folder: songs, covers and lyrics. */
    private(set) var bytes = 0

    @ObservationIgnored private unowned let app: AppModel
    @ObservationIgnored private let folder = URL.applicationSupportDirectory.appending(path: "Tracker Player/downloads")
    @ObservationIgnored private var byKey: [String: Item] = [:]
    @ObservationIgnored private var covers: [String: String] = [:]
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var words: Task<Void, Never>?
    @ObservationIgnored private lazy var reader = LyricsModel(app)

    init(_ app: AppModel) {
        self.app = app
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var place = folder, values = URLResourceValues()
        values.isExcludedFromBackup = true // they can be downloaded again
        try? place.setResourceValues(values)
        let saved = parseJSON(try? String(contentsOf: index, encoding: .utf8)) as? JSON ?? [:]
        items = (saved["items"] as? [JSON] ?? []).compactMap { one in
            guard let raw = one["song"] as? JSON, !one.text("file").isEmpty, there(one.text("file")) else { return nil }
            return Item(song: Song(raw), file: one.text("file"), bytes: (one["bytes"] as? NSNumber)?.intValue ?? 0, at: (one["at"] as? NSNumber)?.doubleValue ?? 0, coverUrl: one.text("cover"))
        }
        waiting = (saved["waiting"] as? [JSON] ?? []).map(Song.init)
        sort()
    }
    private var index: URL { folder.appending(path: "index.json") }
    private func there(_ name: String) -> Bool { FileManager.default.fileExists(atPath: folder.appending(path: name).path) }
    private func name(_ text: String) -> String { Insecure.SHA1.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined() }
    private func sort() {
        byKey = Dictionary(items.map { ($0.id, $0) }) { a, _ in a }
        covers = [:]
        for item in items where !item.coverUrl.isEmpty { covers[item.coverUrl] = name(item.coverUrl) + ".cover"; covers[largeCover(item.coverUrl)] = covers[item.coverUrl] }
        let all = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.fileSizeKey])) ?? []
        bytes = all.reduce(0) { $0 + ((try? $1.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0) }
    }
    private func save() {
        let list = items.map { ["song": $0.song.raw, "file": $0.file, "bytes": $0.bytes, "at": $0.at, "cover": $0.coverUrl] as JSON }
        try? jsonText(["items": list, "waiting": waiting.map(\.raw)] as JSON).write(to: index, atomically: true, encoding: .utf8)
        sort()
    }

    func has(_ song: Song) -> Bool { byKey[song.key] != nil }
    func isWaiting(_ song: Song) -> Bool { waiting.contains(song) }
    func file(_ song: Song) -> URL? { file(song.key) }
    func file(_ key: String) -> URL? { byKey[key].map { folder.appending(path: $0.file) } }
    func coverUrl(_ song: Song) -> String { byKey[song.key]?.coverUrl ?? "" }
    func cover(_ url: String) -> URL? { covers[url].map { folder.appending(path: $0) } }
    func lyrics(_ song: Song) -> JSON? { has(song) ? parseJSON(try? String(contentsOf: folder.appending(path: name(song.key) + ".lyrics"), encoding: .utf8)) as? JSON : nil }
    func keep(_ lyrics: JSON, for song: Song) { if has(song) { try? jsonText(lyrics).write(to: folder.appending(path: name(song.key) + ".lyrics"), atomically: true, encoding: .utf8); sort() } }

    static func can(_ song: Song) -> Bool { song.unavailable.isEmpty && song.link.hasPrefix("/") }
    func add(_ songs: [Song]) {
        // the name of the artist goes along: without a connection its tracker may not be open
        let new = songs.filter { Self.can($0) && !has($0) && !isWaiting($0) }.map { Song($0.raw.merging(["artistName": app.artistOf($0)]) { $1 }) }
        if new.isEmpty { return app.say(songs.count == 1 ? "There is no file to download for this song." : "Every song here that has a file is downloaded.") }
        waiting += new
        app.say(new.count == 1 ? "Downloading \(songHeading(new[0], app.titles))" : "Downloading \(count(new.count, "song"))")
        save()
        run()
    }
    func remove(_ song: Song) {
        if let at = waiting.firstIndex(of: song) { waiting.remove(at: at); if at == 0 { job?.cancel(); job = nil; run() } }
        guard let item = byKey[song.key] else { return save() }
        items.removeAll { $0.id == item.id }
        for old in [item.file, name(item.id) + ".lyrics"] { try? FileManager.default.removeItem(at: folder.appending(path: old)) }
        if !items.contains(where: { $0.coverUrl == item.coverUrl }) { try? FileManager.default.removeItem(at: folder.appending(path: name(item.coverUrl) + ".cover")) }
        save()
    }
    func removeAll() {
        job?.cancel(); job = nil; waiting = []
        for item in items { remove(item.song) }
        save()
    }

    /** One song after the other. What did not finish goes on when the app opens again or the connection comes back. */
    func run() {
        if job == nil, !waiting.isEmpty, !app.offline {
            job = Task {
                while let song = waiting.first, !Task.isCancelled {
                    part = 0
                    let problem = await fetch(song)
                    if Task.isCancelled { return }
                    if problem == "offline" { break }
                    waiting.removeAll { $0 == song }
                    save()
                    if let problem { app.say("\(songHeading(song, app.titles)): \(problem)") }
                    readLyrics()
                }
                job = nil
            }
        }
        readLyrics()
    }

    private func fetch(_ song: Song) async -> String? {
        guard let from = Site.address(song.link) else { return "there is no file to download." }
        do {
            let (half, reply) = try await app.site.web.download(from: from, delegate: Meter { part in Task { @MainActor in self.part = part } })
            let status = (reply as? HTTPURLResponse)?.statusCode ?? 0
            guard status == 200 else { return "the server answered \(status), so it wasn't downloaded." }
            let size = (try? half.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
            let start = (try? FileHandle(forReadingFrom: half).read(upToCount: 12)) ?? Data()
            guard size > 0, reply.expectedContentLength <= 0 || Int64(size) == reply.expectedContentLength else { return "the file didn't arrive whole. Try again." }
            guard let kind = audioKind([UInt8](start)) else { return "that link holds no song file." }
            if Task.isCancelled { return nil }
            let file = name(song.key) + "." + kind, target = folder.appending(path: file)
            try? FileManager.default.removeItem(at: target)
            try FileManager.default.moveItem(at: half, to: target)
            let cover = app.coverFor(song.era, song)
            if !cover.isEmpty, !there(name(cover) + ".cover") {
                for url in [largeCover(cover), cover] { if let address = Site.address(url), let (data, reply) = try? await Pictures.shared.web.data(from: address), (reply as? HTTPURLResponse)?.statusCode == 200 { try? data.write(to: folder.appending(path: name(cover) + ".cover")); break } }
            }
            if Task.isCancelled { try? FileManager.default.removeItem(at: target); return nil }
            items.insert(Item(song: song, file: file, bytes: size, at: Date().timeIntervalSince1970, coverUrl: cover), at: 0)
            return nil
        } catch let error as URLError { return error.code == .cancelled ? nil : app.offline || error.code == .notConnectedToInternet ? "offline" : "the connection dropped. Try again." }
        catch { return "it couldn't be saved. Is there enough free space?" }
    }
    /** The lyrics come after the song, since the site may have to listen to it first. */
    private func readLyrics() {
        guard words == nil, !app.offline else { return }
        words = Task {
            var tried: Set<String> = []
            while !app.offline, let item = items.first(where: { !tried.contains($0.id) && !there(name($0.id) + ".lyrics") }) {
                tried.insert(item.id)
                if let found = await reader.fetch(item.song) { keep(found, for: item.song) }
            }
            words = nil
        }
    }

    /** What is only kept to show faster: covers and moving covers. */
    static func cached() -> Int {
        let moving = (try? FileManager.default.contentsOfDirectory(at: URL.cachesDirectory.appending(path: "moving"), includingPropertiesForKeys: [.fileSizeKey])) ?? []
        return moving.reduce(Pictures.shared.web.configuration.urlCache?.currentDiskUsage ?? 0) { $0 + ((try? $1.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0) }
    }
    static func clearCached() { Pictures.shared.web.configuration.urlCache?.removeAllCachedResponses(); try? FileManager.default.removeItem(at: URL.cachesDirectory.appending(path: "moving")) }
    static var free: Int { Int((try? URL.applicationSupportDirectory.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]).volumeAvailableCapacityForImportantUsage) ?? 0) }
}

private final class Meter: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    let tell: @Sendable (Double) -> Void
    private var watch: NSKeyValueObservation?
    init(_ tell: @escaping @Sendable (Double) -> Void) { self.tell = tell }
    func urlSession(_ session: URLSession, didCreateTask task: URLSessionTask) { watch = task.progress.observe(\.fractionCompleted) { [tell] progress, _ in tell(progress.fractionCompleted) } }
}

func size(_ bytes: Int) -> String { ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file) }

/** The downloaded songs, what they take up, and ways to make room. */
struct DownloadsScreen: View {
    @Environment(\.side) private var side
    @Environment(\.desk) private var desk
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @AppStorage("app.downloadsOrder") private var order = "new"
    @State private var cached = 0
    @State private var free = 0
    var body: some View {
        let down = model.downloads, songs = shown(down)
        List {
            VStack(alignment: .leading, spacing: 0) {
                SheetTop(title: "Downloads", sub: down.items.isEmpty ? "Plays without a connection" : "\(count(down.items.count, "song")) · \(size(down.bytes))", back: ("Library", { nav.playlist = [] })) { nav.open = false }.padding(.horizontal, -side)
                if !songs.isEmpty { PlayRow { play(nil, false) } shuffle: { play(nil, true) }.padding(.bottom, 18) }
                SetGroup("Storage") {
                    fact("Downloaded songs", size(down.bytes))
                    if model.edits.count > 0 { fact("Edited songs", "\(model.edits.count) · \(size(model.edits.bytes))") }
                    HStack { RowText(label: "Kept covers", note: "\(size(cached)). They load again when needed"); SmallPill(text: "Clear") { Downloads.clearCached(); cached = Downloads.cached(); model.say("Kept covers cleared") } }.frame(minHeight: 60)
                    fact("Free on this device", size(free))
                    if down.items.count > 1 { PickRow(label: "Order", value: order, choices: [("new", "Newest first"), ("big", "Largest first"), ("name", "By title")]) { order = $0 } }
                    if !down.items.isEmpty {
                        Button { nav.ask = Ask(title: "Remove All Downloads?", text: "\(count(down.items.count, "song")) and their lyrics will be removed from this device. Your playlists stay.", button: "Remove", danger: true) { _ in down.removeAll(); model.say("Downloads removed") } } label: {
                            Text("Remove all downloads").font(.system(size: 15, weight: .medium)).foregroundStyle(Color(red: 1, green: 0.42, blue: 0.42)).frame(maxWidth: .infinity, minHeight: 51, alignment: .leading).contentShape(.rect)
                        }.buttonStyle(Press()).accessibilityIdentifier("remove-downloads")
                    }
                }
            }.upTo(620).padding(.horizontal, side).padding(.bottom, 12).flat()
            ForEach(down.waiting) { song in
                let first = song == down.waiting.first
                SongRow(song: song, cover: true, showEra: true, end: AnyView(HStack(spacing: 0) {
                    Text(first ? "\(Int(down.part * 100))%" : "Waiting").font(.system(size: 12.5).monospacedDigit()).foregroundStyle(look.soft58)
                    RoundBtn(icon: "close", label: "Stop downloading", size: 44, drawing: 14, tint: look.soft58) { down.remove(song) }
                })) { model.play(song) }.flat()
            }
            if down.items.isEmpty, down.waiting.isEmpty { EmptyNote(text: "Nothing downloaded yet.\nTap the three dots by a song, then Download for offline.").flat() }
            ForEach(songs) { item in
                SongRow(song: item.song, cover: true, showEra: true, end: AnyView(HStack(spacing: 0) { Text(size(item.bytes)).font(.system(size: 12.5).monospacedDigit()).foregroundStyle(look.soft58); SongMenu(song: item.song) })) { play(item.song, nil) }.flat()
            }
        }.plainList().accessibilityIdentifier("downloads").onAppear { cached = Downloads.cached(); free = Downloads.free }.onChange(of: down.bytes) { free = Downloads.free }
    }
    private func shown(_ down: Downloads) -> [Downloads.Item] {
        switch order { case "big": down.items.sorted { $0.bytes > $1.bytes }; case "name": down.items.sorted { $0.song.name.localizedStandardCompare($1.song.name) == .orderedAscending }; default: down.items }
    }
    private func play(_ song: Song?, _ shuffled: Bool?) {
        model.play(Playlist(["id": "downloads", "name": "Downloads", "songs": shown(model.downloads).map(\.song.raw)]), from: song, shuffled: shuffled)
    }
    private func fact(_ name: String, _ value: String) -> some View { HStack { RowText(label: name); Text(value).font(.system(size: 15).monospacedDigit()).foregroundStyle(look.soft58) }.frame(minHeight: 51).accessibilityElement(children: .combine) }
}
