import AuthenticationServices
import Core
import CryptoKit
import SwiftUI

/** Plays sent to the listener's Last.fm, by the same rules as the site. */
@MainActor @Observable final class LastFm {
    private(set) var key: String
    var auto: Bool { didSet { store["lastfmAutoScrobble"] = auto ? "1" : "0" } }
    /** Whether the song that is on was sent already. */
    private(set) var sent = false
    @ObservationIgnored private var song: Song?
    @ObservationIgnored private var since = Date()
    @ObservationIgnored private var told = false
    @ObservationIgnored private var notBefore = Date.distantPast
    private let site: Site, store: Store
    /** What Last.fm gave this app is as good as a password: it stays out of the synced settings and out of backups. */
    @ObservationIgnored private var file = URL.applicationSupportDirectory.appending(path: "Tracker Player/lastfm")

    init(site: Site, store: Store) {
        self.site = site; self.store = store
        key = (try? String(contentsOf: file, encoding: .utf8)) ?? ""
        auto = store.flag("lastfmAutoScrobble")
    }
    private func keep(_ new: String) {
        key = new
        if new.isEmpty { try? FileManager.default.removeItem(at: file); return }
        do {
            try Data(new.utf8).write(to: file, options: .atomic)
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
            var values = URLResourceValues(); values.isExcludedFromBackup = true
            try file.setResourceValues(values)
        } catch { model.say("Last.fm is connected, but only until the app closes. Is the storage full?") }
    }

    func connect(_ browser: WebAuthenticationSession) async {
        let secret = SymmetricKey(size: .bits256).withUnsafeBytes { Self.hex($0) }
        let reply = await site.send("/lastfm/status")
        if reply.ok, reply.json["configured"] as? Bool == false { return model.say("Last.fm isn't set up on this server yet.") }
        let page = Site.address("/lastfm/login?app=\(Self.hex(SHA256.hash(data: Data(secret.utf8))))")!
        do {
            let answer = try await browser.authenticate(using: page, callbackURLScheme: "trackerplayer")
            let code = URLComponents(url: answer, resolvingAgainstBaseURL: false)?.queryItems?.first { $0.name == "code" }?.value ?? ""
            let given = await site.send("/lastfm/app-session", ["code": code, "secret": secret])
            let new = given.json.text("key")
            guard given.ok, !new.isEmpty else { return model.say("Couldn't connect to Last.fm. Try again.") }
            keep(new)
            model.say("Last.fm connected")
        } catch let error as ASWebAuthenticationSessionError where error.code == .canceledLogin {
        } catch { model.say("Couldn't open the Last.fm login. Try again.") }
    }
    func disconnect() { keep(""); model.say("Last.fm disconnected") }
    private static func hex(_ bytes: some Sequence<UInt8>) -> String { bytes.map { String(format: "%02x", $0) }.joined() }

    func started(_ new: Song) { song = new; since = .now; told = false; sent = false; notBefore = .distantPast }
    /** Called every second while a song plays. */
    func tick(at: Double, of length: Double) {
        guard auto, !key.isEmpty, let song else { return }
        if !told, Date().timeIntervalSince(since) >= 25 { told = true; Task { await post("now-playing", facts(song)) } }
        if !sent, Date() >= notBefore, at >= scrobbleAt(length) { scrobble() }
    }
    func scrobble() {
        guard let song else { return model.say("Play a song first") }
        if sent { return model.say("Already scrobbled") }
        sent = true
        let manual = !auto, length = trackSeconds(song.length)
        if manual { model.say("Scrobbling…") }
        var body = facts(song)
        body["album"] = "\(model.artistOf(song)) Tracker: \(song.era.isEmpty ? "Unknown Era" : song.era)"
        body["timestamp"] = Int(Date().timeIntervalSince1970) - 120
        if length > 0 { body["duration"] = length }
        Task {
            let reply = await post("scrobble", body), ignored = reply.json.text("ignored")
            if reply.ok, ignored.isEmpty || ignored == "0" { if manual { model.say("Scrobbled \(songHeading(song, model.titles))") }; return }
            if reply.ok { model.say("Last.fm: \(reply.json.text("ignoredMessage").isEmpty ? "it ignored this song" : reply.json.text("ignoredMessage"))") }
            // once more a little later, unless Last.fm does not want the song at all
            if self.song == song, manual || !reply.ok { sent = false; notBefore = .now + 60 }
        }
    }
    private func facts(_ song: Song) -> JSON { ["artist": model.artistOf(song), "track": song.name.isEmpty ? "Unknown Track" : song.name, "era": song.era.isEmpty ? "Unknown Era" : song.era] }
    @discardableResult private func post(_ what: String, _ body: JSON) async -> Reply {
        let used = key
        let reply = await site.send("/lastfm/\(what)", body.merging(["lastfmSessionKey": used]) { $1 })
        if [400, 401, 403].contains(reply.status), key == used { keep(""); model.say("Last.fm ended the connection. Connect it again in Settings.") }
        else if !reply.ok { model.say("Couldn't reach Last.fm.") }
        return reply
    }
}

struct LastFmSettings: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    @Environment(\.webAuthenticationSession) private var browser
    var body: some View {
        let on = !model.lastFm.key.isEmpty
        SetGroup("Last.fm") {
            HStack {
                RowText(label: "Last.fm")
                Button {
                    if on { nav.ask = Ask(title: "Disconnect Last.fm?", text: "Songs will stop scrobbling from this device. You can connect again any time.", button: "Disconnect", danger: true) { _ in model.lastFm.disconnect() } }
                    else { Task { await model.lastFm.connect(browser) } }
                } label: { Text(on ? "Connected" : "Connect").font(.system(size: 13, weight: .semibold)).tracking(-0.1).foregroundStyle(on ? look.bright : look.text).padding(.horizontal, 14).frame(height: 32).background(on ? look.soft : look.surfaceHigh, in: .capsule).padding(.vertical, 6).contentShape(.rect) }
                    .buttonStyle(Press()).padding(.vertical, -6).accessibilityIdentifier("lastfm")
            }.frame(minHeight: 54)
            Switched(label: "Scrobble automatically", note: "Off: use Scrobble in the song's ⋯ menu", on: model.lastFm.auto) { model.lastFm.auto = $0 }
        }
    }
}
