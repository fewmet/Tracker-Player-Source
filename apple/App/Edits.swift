import AVFoundation
import Core
import CryptoKit
import SwiftUI
import WebKit

/** Songs people edited: which parts stay, and the finished sound that plays in place of the file. The file itself stays as it is. With an account the parts follow it (Core/EditSync), and every device makes the sound itself. */
@MainActor @Observable final class Edits {
    private struct Kept { var mine: EditSync.Mine; let file: String; var edit: SongEdit { mine.edit } }
    private var items: [String: Kept] = [:]
    private(set) var bytes = 0
    var count: Int { items.count }
    @ObservationIgnored private unowned let app: AppModel
    @ObservationIgnored private let folder = URL.applicationSupportDirectory.appending(path: "edits")
    private var index: URL { folder.appending(path: "index.json") }

    init(_ app: AppModel) {
        self.app = app
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        for (key, one) in parseJSON(try? String(contentsOf: index, encoding: .utf8)) as? [String: JSON] ?? [:] {
            guard let edit = SongEdit(one.text("edit")), !one.text("file").isEmpty, FileManager.default.fileExists(atPath: folder.appending(path: one.text("file")).path) else { continue }
            items[key] = Kept(mine: .init(link: one.text("link"), edit: edit, changed: (one["changed"] as? NSNumber)?.doubleValue), file: one.text("file"))
        }
        for (key, one) in parseJSON(app.store["app.editsGone"]) as? [String: JSON] ?? [:] { gone[key] = .init(link: one.text("link"), changed: (one["changed"] as? NSNumber)?.doubleValue ?? 0) }
        sum()
    }
    private func size(_ file: URL) -> Int { (try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.intValue ?? 0 }
    private func sum() { bytes = items.values.reduce(0) { $0 + size(folder.appending(path: $1.file)) } }

    func of(_ song: Song?) -> SongEdit? { song.flatMap { items[$0.key]?.edit } }
    func file(_ song: Song) -> URL? { items[song.key].map { folder.appending(path: $0.file) } }

    /** Where a finished sound comes in. One from another device must not get into what the listener saves at that moment. */
    private func half(_ made: Bool) -> URL { folder.appending(path: made ? "made.half" : "new.half") }
    func begin(made: Bool) { try? FileManager.default.removeItem(at: half(made)); FileManager.default.createFile(atPath: half(made).path, contents: nil) }
    // a piece that doesn't fit is noticed when the sound is kept: its length is wrong then
    func piece(_ data: Data, made: Bool) {
        let half = half(made)
        guard let out = try? FileHandle(forWritingTo: half) else { return }
        defer { try? out.close() }
        _ = try? out.seekToEnd()
        try? out.write(contentsOf: data)
    }
    /** Keeps what the listener made, with the sound that came in, or takes the edit of the song away. */
    func keep(_ edit: SongEdit?, for song: Song) throws {
        let now = Date().timeIntervalSince1970
        try put(edit, song.key, song.link, changed: now, made: false)
        // other devices have to hear that an edit is gone
        gone[song.key] = edit == nil && app.store["app.editsAccount"] != nil ? .init(link: song.link, changed: now) : nil
        keepGone()
        Task { await sync() }
    }
    private func put(_ edit: SongEdit?, _ key: String, _ link: String, changed: Double, made: Bool) throws {
        let at = key == app.current?.key ? of(app.current)?.toFile(app.position) ?? app.position : nil
        let old = items[key].map { folder.appending(path: $0.file) }
        var next = items
        next[key] = nil
        if let edit {
            let half = half(made)
            guard let read = try? FileHandle(forReadingFrom: half), let head = try? read.read(upToCount: 44), head.count == 44 else { throw CocoaError(.fileReadCorruptFile) }
            try? read.close()
            guard (0..<4).reduce(0, { $0 + Int(head[40 + $1]) << (8 * $1) }) + 44 == size(half) else { throw CocoaError(.fileWriteOutOfSpace) }
            // a name of its own for every edit, so that the player sees that it is another file
            let name = Insecure.SHA1.hash(data: Data(key.utf8)).map { String(format: "%02x", $0) }.joined() + "-\(Int(Date().timeIntervalSince1970 * 1000)).wav"
            try FileManager.default.moveItem(at: half, to: folder.appending(path: name))
            next[key] = Kept(mine: .init(link: link, edit: edit, changed: changed), file: name)
        }
        try write(next)
        sum()
        app.editChanged(at: at)
        if let old { try? FileManager.default.removeItem(at: old) }
    }
    private func write(_ next: [String: Kept]) throws {
        try jsonText(next.mapValues { one in
            var raw: JSON = ["edit": one.edit.text, "file": one.file, "link": one.mine.link]
            if let changed = one.mine.changed { raw["changed"] = changed }
            return raw
        }).write(to: index, atomically: true, encoding: .utf8)
        items = next
    }

    // ---- the account ----

    @ObservationIgnored private var gone: [String: EditSync.Gone] = [:]
    private func keepGone() { app.store["app.editsGone"] = gone.isEmpty ? nil : jsonText(gone.mapValues { ["link": $0.link, "changed": $0.changed] as JSON }) }
    @ObservationIgnored private var wanted: [EditSync.Theirs] = []
    @ObservationIgnored private var failed: Set<String> = []
    @ObservationIgnored private var syncing = false
    @ObservationIgnored private var again = false
    /** The edit from another device whose sound is being made. The number keeps apart what an earlier page or its clock still says. */
    struct Job { let one: EditSync.Theirs, turn: Int }
    private(set) var making: Job?
    @ObservationIgnored private var turns = 0
    /** A page only works while the app is on screen: behind a locked screen nothing is made, and a sound that was being made starts over afterwards. */
    @ObservationIgnored private var inFront = true
    func cameBack() { inFront = true; tryAgain() }
    func wentAway() { inFront = false; making = nil }

    func sync() async {
        if syncing { again = true; return }
        syncing = true
        repeat { again = false; await syncNow() } while again
        syncing = false
        make()
    }
    private func syncNow() async {
        guard let who = await app.account() else { wanted = []; return }
        let first = app.store["app.editsAccount"] != who // all of this device's edits are new to this account
        if first { gone = [:]; keepGone() }
        let mine = items, left = gone
        let reply = await app.site.send("/api/me/edits", ["edits": EditSync.outgoing(mine.mapValues(\.mine), left, first: first, now: Date().timeIntervalSince1970)])
        guard reply.ok, let theirs = EditSync.answer(reply.json), await app.account() == who else { return }
        app.store["app.editsAccount"] = who
        // what was changed here since then, or not taken by the site, is sent next time
        var next = items
        for one in theirs {
            if let sent = mine[one.key], !sent.mine.link.isEmpty, next[one.key]?.file == sent.file { next[one.key]!.mine.changed = 0 }
            if let sent = left[one.key], gone[one.key] == sent { gone[one.key] = nil }
        }
        try? write(next)
        keepGone()
        wanted = theirs
    }
    /** One at a time, and never the song that is on: it goes on as it started. */
    func make() {
        while inFront, making == nil, let one = wanted.first(where: { !failed.contains($0.key) && $0.key != app.current?.key && EditSync.isNew($0, items[$0.key]?.mine, gone[$0.key]) }) {
            if one.edit != nil {
                turns += 1
                let job = Job(one: one, turn: turns)
                making = job
                Task { try? await Task.sleep(for: .seconds(240)); made(nil, job) } // a page that never answers
            } else { do { try put(nil, one.key, one.link, changed: 0, made: true) } catch { failed.insert(one.key) } }
        }
    }
    /** The sound came in; nil when it could not be made. */
    @discardableResult func made(_ edit: SongEdit?, _ job: Job) -> Bool {
        guard making?.turn == job.turn else { return false }
        let one = job.one
        defer { making = nil; make() }
        guard let edit else { failed.insert(one.key); return false }
        // it may have started, or been changed here, in the meantime
        if one.key == app.current?.key || !EditSync.isNew(one, items[one.key]?.mine, gone[one.key]) { return false }
        do { try put(edit, one.key, one.link, changed: 0, made: true); return true } catch { failed.insert(one.key); return false }
    }
    /** What failed without a connection is tried again. */
    func tryAgain() { failed = []; Task { await sync() } }
    /** Edits from before this didn't say which file they are of. The song does. */
    func learn(_ songs: [Song]) {
        if !items.values.contains(where: \.mine.link.isEmpty) { return }
        var next = items, found = false
        for song in songs where next[song.key]?.mine.link.isEmpty == true && song.link.hasPrefix("/") { next[song.key]!.mine.link = song.link; found = true }
        if found, (try? write(next)) != nil { Task { await sync() } }
    }
}

/** The site's song editor (editor.js), which is inside the app, so it opens without a connection. */
struct EditorScreen: View {
    let song: Song, close: () -> Void
    @State private var resume = false
    var body: some View {
        ZStack {
            Color(red: 16 / 255, green: 17 / 255, blue: 19 / 255).ignoresSafeArea()
            EditorPage(key: song.key, link: song.link, song: song, close: close).ignoresSafeArea()
        }.accessibilityIdentifier("editor")
            .onAppear { if model.playing { resume = true; model.playPause() } }
            .onDisappear { if resume, !model.playing { model.playPause() } }
    }
}

/** Gives the editor its page and the song, and keeps what it sends: the finished sound in pieces, then the parts. */
@MainActor final class EditorTalk: NSObject, WKScriptMessageHandler, WKNavigationDelegate, WKURLSchemeHandler {
    private static let scheme = "tracker-editor"
    let page: EditorPage
    private var asked: Set<ObjectIdentifier> = []
    init(_ page: EditorPage) { self.page = page }

    func make() -> WKWebView {
        let settings = WKWebViewConfiguration()
        settings.websiteDataStore = .nonPersistent()
        settings.mediaTypesRequiringUserActionForPlayback = []
        settings.setURLSchemeHandler(self, forURLScheme: Self.scheme)
        settings.userContentController.add(self, name: "TrackerApp")
        let view = WKWebView(frame: .zero, configuration: settings)
        view.navigationDelegate = self
        view.underPageBackgroundColor = .black
        #if os(iOS)
        view.isOpaque = false
        view.backgroundColor = .black
        view.scrollView.isScrollEnabled = false
        view.scrollView.contentInsetAdjustmentBehavior = .never
        #endif
        view.load(URLRequest(url: URL(string: Self.scheme + "://app/")!))
        return view
    }
    static func end(_ view: WKWebView) { view.stopLoading(); view.configuration.userContentController.removeScriptMessageHandler(forName: "TrackerApp") }

    func webView(_ view: WKWebView, didFinish _: WKNavigation!) {
        func parts(_ edit: SongEdit?) -> Any { edit.flatMap { (parseJSON($0.text) as? JSON)?["parts"] } ?? NSNull() }
        guard let song = page.song else { view.evaluateJavaScript("makeEdit(\(jsonText(parts(page.making?.one.edit))))"); return }
        view.evaluateJavaScript("editor ? true : openEditor(\(jsonText(["title": songHeading(song, model.titles), "look": model.store["trackerEditorLook"] ?? EditorPage.usual, "parts": parts(model.edits.of(song))] as JSON)))")
    }
    func webView(_: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
        decisionHandler(action.request.url?.scheme == Self.scheme ? .allow : .cancel)
    }

    func webView(_: WKWebView, start task: any WKURLSchemeTask) {
        let id = ObjectIdentifier(task), url = task.request.url!, key = page.key, link = page.link
        asked.insert(id)
        Task {
            var data: Data?, type = "application/octet-stream"
            switch url.path {
            case "", "/": data = Data(editorPage.utf8); type = "text/html; charset=utf-8"
            case "/song": data = await Self.file(key, link).flatMap { try? Data(contentsOf: $0) }
            case "/song.wav": if let file = await Self.file(key, link) { data = await Task.detached { Self.wav(file, ogg: link.hasPrefix("/stream/")) }.value }
            default: break
            }
            guard asked.remove(id) != nil else { return } // the page went away meanwhile
            task.didReceive(HTTPURLResponse(url: url, statusCode: data == nil ? 404 : 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": type, "Content-Length": "\(data?.count ?? 0)"])!)
            task.didReceive(data ?? Data())
            task.didFinish()
        }
    }
    func webView(_: WKWebView, stop task: any WKURLSchemeTask) { asked.remove(ObjectIdentifier(task)) }

    private static var got: (key: String, file: URL)?
    private static func file(_ key: String, _ link: String) async -> URL? {
        if let here = model.downloads.file(key) { return here }
        if let got, got.key == key, FileManager.default.fileExists(atPath: got.file.path) { return got.file }
        guard let from = Site.address(link), let (half, reply) = try? await model.site.web.download(from: from), (reply as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        let file = FileManager.default.temporaryDirectory.appending(path: "to-edit-\(UUID().uuidString)")
        if let got { try? FileManager.default.removeItem(at: got.file) }
        guard (try? FileManager.default.moveItem(at: half, to: file)) != nil else { return nil }
        got = (key, file)
        return file
    }
    /** The song as plain sound, read by Apple's own reader, for a page that can't open the file. */
    private nonisolated static func wav(_ file: URL, ogg: Bool) -> Data? {
        let from = FileManager.default.temporaryDirectory.appending(path: "read-\(UUID().uuidString).\(ogg ? "ogg" : file.pathExtension)"), to = from.appendingPathExtension("wav")
        defer { try? FileManager.default.removeItem(at: from); try? FileManager.default.removeItem(at: to) }
        do {
            try FileManager.default.copyItem(at: file, to: from)
            let read = try AVAudioFile(forReading: from)
            let sort: [String: Any] = [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: read.processingFormat.sampleRate, AVNumberOfChannelsKey: read.processingFormat.channelCount,
                                       AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false]
            try { // the file is finished when it goes out of here
                let write = try AVAudioFile(forWriting: to, settings: sort)
                guard let room = AVAudioPCMBuffer(pcmFormat: read.processingFormat, frameCapacity: 65536) else { throw CocoaError(.fileReadCorruptFile) }
                while read.framePosition < read.length { try read.read(into: room); if room.frameLength == 0 { break }; try write.write(from: room) }
            }()
            return try Data(contentsOf: to)
        } catch { return nil }
    }

    func userContentController(_: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let text = message.body as? String, let said = parseJSON(text) as? JSON else { return }
        switch said.text("does") {
        case "close": page.close()
        case "look": model.store["trackerEditorLook"] = said.text("data")
        case "failed": if let one = page.making { model.edits.made(nil, one) }
        case "begin": model.edits.begin(made: page.making != nil)
        case "piece": if let data = Data(base64Encoded: said.text("data")) { model.edits.piece(data, made: page.making != nil) }
        case "save":
            if let one = page.making { message.webView?.evaluateJavaScript("saved(true)"); model.edits.made(SongEdit(said.text("data")), one); return }
            guard let song = page.song else { return }
            let whole = (parseJSON(said.text("data")) as? JSON)?["parts"] is NSNull, edit = SongEdit(said.text("data"))
            var done = whole || edit != nil
            if done { do { try model.edits.keep(edit, for: song) } catch { done = false } }
            message.webView?.evaluateJavaScript("saved(\(done))")
            if done { model.say(whole ? "The whole song plays again" : model.username == nil ? "Edited. It plays like this on this device" : "Edited. It plays like this on all your devices") }
        default: break
        }
    }
}

struct EditorPage {
    let key, link: String
    /** The song for the editor; without one the page only makes the sound of `making`. */
    var song: Song?, making: Edits.Job?
    let close: () -> Void
    init(key: String, link: String, song: Song? = nil, making: Edits.Job? = nil, close: @escaping () -> Void = {}) { self.key = key; self.link = link; self.song = song; self.making = making; self.close = close }
    @MainActor func makeCoordinator() -> EditorTalk { EditorTalk(self) }
    #if os(iOS)
    static let usual = "lab"
    #else
    static let usual = "lynx"
    #endif
}
#if os(iOS)
extension EditorPage: UIViewRepresentable {
    func makeUIView(context: Context) -> WKWebView { context.coordinator.make() }
    func updateUIView(_: WKWebView, context _: Context) {}
    static func dismantleUIView(_ view: WKWebView, coordinator _: EditorTalk) { EditorTalk.end(view) }
}
#else
extension EditorPage: NSViewRepresentable {
    func makeNSView(context: Context) -> WKWebView { context.coordinator.make() }
    func updateNSView(_: WKWebView, context _: Context) {}
    static func dismantleNSView(_ view: WKWebView, coordinator _: EditorTalk) { EditorTalk.end(view) }
}
#endif
