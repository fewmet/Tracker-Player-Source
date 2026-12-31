import Core
import CryptoKit
import Foundation

struct Reply {
    let status: Int, text: String
    var ok: Bool { (200...299).contains(status) }
    var json: JSON { parseJSON(text) as? JSON ?? [:] }
    var error: String {
        if status == 0 { return "Can't reach the server. Check your connection." }
        let said = json.text("error")
        return said.isEmpty ? "Something went wrong. Try again." : said
    }
}

func encode(_ text: String) -> String { text.addingPercentEncoding(withAllowedCharacters: CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_.~"))! }

/** Talks to the site, and keeps a copy of its lists so the app opens full even without a connection. */
final class Site: Sendable {
    #if targetEnvironment(simulator)
    /** The tests log in to a pretend site (tools/fake-site.py). An app on a real device only knows the real one. */
    static let home = ProcessInfo.processInfo.environment["TP_SITE"] ?? "https://trackerplayer.duckdns.org"
    #else
    static let home = "https://trackerplayer.duckdns.org"
    #endif
    static func address(_ link: String) -> URL? { URL(string: link.hasPrefix("/") ? home + link : link) }
    static let agent = "TrackerPlayer-Apple/\(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1")"

    private let saved: URL
    /** The system keeps the login cookie between starts by itself. */
    let web: URLSession
    init() {
        saved = URL.applicationSupportDirectory.appending(path: "Tracker Player/site")
        try? FileManager.default.createDirectory(at: saved, withIntermediateDirectories: true)
        let settings = URLSessionConfiguration.default
        settings.urlCache = nil // the lists have their own copies
        settings.timeoutIntervalForRequest = 30
        settings.httpAdditionalHeaders = ["User-Agent": Self.agent]
        web = URLSession(configuration: settings)
    }
    var hasSession: Bool { HTTPCookieStorage.shared.cookies(for: URL(string: Self.home)!)?.contains { $0.name == "tp_session" } == true }

    func send(_ path: String, _ body: JSON? = nil, method: String? = nil) async -> Reply { await send(path, text: body.map(jsonText), method: method) }
    func send(_ path: String, text body: String?, method: String? = nil) async -> Reply {
        guard let url = Self.address(path) else { return Reply(status: 0, text: "") }
        var request = URLRequest(url: url)
        request.httpMethod = method ?? (body == nil ? "GET" : "POST")
        request.setValue("1", forHTTPHeaderField: "X-TP")
        if let body { request.httpBody = Data(body.utf8); request.setValue("application/json", forHTTPHeaderField: "Content-Type") }
        guard let (data, reply) = try? await web.data(for: request) else { return Reply(status: 0, text: "") }
        return Reply(status: (reply as? HTTPURLResponse)?.statusCode ?? 0, text: String(decoding: data, as: UTF8.self))
    }

    private func file(_ path: String) -> URL { saved.appending(path: Insecure.SHA1.hash(data: Data(path.utf8)).map { String(format: "%02x", $0) }.joined()) }
    func saved(_ path: String) async -> String? { try? String(contentsOf: file(path), encoding: .utf8) }

    /** The newest answer, or nil when it is the same as the saved one. Throws when the site can't be reached. */
    func newer(_ path: String, keep: (String) -> Bool = { _ in true }) async throws -> String? {
        let copy = file(path), tag = copy.appendingPathExtension("tag")
        var request = URLRequest(url: Self.address(path)!, cachePolicy: .reloadIgnoringLocalCacheData)
        if FileManager.default.fileExists(atPath: copy.path), let known = try? String(contentsOf: tag, encoding: .utf8) { request.setValue(known, forHTTPHeaderField: "If-None-Match") }
        let (data, reply) = try await web.data(for: request)
        let http = reply as! HTTPURLResponse
        if http.statusCode == 304 { return nil }
        guard http.statusCode == 200 else { throw URLError(.badServerResponse) }
        let text = String(decoding: data, as: UTF8.self)
        if keep(text) {
            try? FileManager.default.removeItem(at: tag) // a half-written list must not be taken for a finished one
            if (try? data.write(to: copy, options: .atomic)) != nil, let mark = http.value(forHTTPHeaderField: "ETag") { try? mark.write(to: tag, atomically: true, encoding: .utf8) }
        }
        return text
    }
}

/** Settings and playlists under the site's own names. What an account needs to know about them is in Core/Saved. */
@MainActor final class Store {
    private let box = UserDefaults.standard
    var onChange: () -> Void = {}

    subscript(key: String) -> String? {
        get { box.string(forKey: key) }
        set {
            if box.string(forKey: key) == newValue { return }
            box.set(newValue, forKey: key)
            if Saved.synced(key) { unsent[key] = Date().timeIntervalSince1970; onChange() }
        }
    }
    func flag(_ key: String) -> Bool { self[key] == "1" }

    /** Changes the account has not got yet, each with the moment it was made. */
    private(set) var unsent: [String: Double] {
        get { box.dictionary(forKey: "app.unsent") as? [String: Double] ?? [:] }
        set { box.set(newValue, forKey: "app.unsent") }
    }
    func sent(_ changes: [String: Double]) { unsent = unsent.filter { changes[$0.key] != $0.value } }

    var synced: [String: String] { box.dictionaryRepresentation().filter { Saved.synced($0.key) }.compactMapValues { $0 as? String } }

    /** `seen` is what `unsent` was when `result` was worked out: anything changed since then stays as it is here. */
    func replaceSynced(_ result: [String: String], seen: [String: Double]) {
        let changedMeanwhile = unsent.filter { seen[$0.key] != $0.value }
        for key in synced.keys where result[key] == nil && changedMeanwhile[key] == nil { box.removeObject(forKey: key) }
        for (key, value) in result where changedMeanwhile[key] == nil { box.set(value, forKey: key) }
        box.set(result.filter { $0.key.hasPrefix("trackerPlaylists") }, forKey: "app.agreed")
    }
    /** The playlists as this device and the account last agreed on, to tell a deleted one from a new one. */
    var agreed: [String: String] { box.dictionary(forKey: "app.agreed") as? [String: String] ?? [:] }
}
