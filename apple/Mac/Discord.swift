import Core
import Foundation

/** Shows the playing song on the person's Discord profile, through the socket Discord opens on their own Mac. A missing or stuck Discord never holds up the app. */
final class Discord: @unchecked Sendable {
    /** Public, not a secret: https://discord.com/developers/applications */
    private static let app = "1587412272823668839"
    private let line = DispatchQueue(label: "discord")
    private var wanted: JSON?, shown = "null", socket: Int32 = -1, nonce = 0, busy = false, rest = Date.distantPast

    /** Nil when nothing plays. */
    func show(_ activity: JSON?) { line.async { self.wanted = activity; self.soon() } }

    /** Waits a moment, because a song change is several events in a row, and Discord takes 5 updates in 20 seconds. */
    private func soon() {
        if busy { return }
        busy = true
        line.asyncAfter(deadline: .now() + max(rest.timeIntervalSinceNow, 0.5)) { [self] in
            busy = false
            let text = wanted.map(Discord.sorted) ?? "null"
            if text == shown { return }
            rest = Date().addingTimeInterval(4)
            nonce += 1
            if socket >= 0 || connect(), send(1, jsonText(["cmd": "SET_ACTIVITY", "nonce": "\(nonce)", "args": ["pid": ProcessInfo.processInfo.processIdentifier, "activity": wanted ?? NSNull()] as JSON] as JSON)), answered() { shown = text }
            else {
                hangUp()
                if wanted != nil { rest = Date().addingTimeInterval(15); soon() } // Discord may be opened later
            }
        }
    }
    private static func sorted(_ value: JSON) -> String { (try? JSONSerialization.data(withJSONObject: value, options: .sortedKeys)).map { String(decoding: $0, as: UTF8.self) } ?? "" }
    private func hangUp() { if socket >= 0 { close(socket) }; socket = -1; shown = "null" }

    private func connect() -> Bool {
        for n in 0..<10 {
            var place = sockaddr_un()
            place.sun_family = sa_family_t(AF_UNIX)
            let path = FileManager.default.temporaryDirectory.appending(path: "discord-ipc-\(n)").path
            guard path.utf8.count < MemoryLayout.size(ofValue: place.sun_path) else { return false }
            withUnsafeMutableBytes(of: &place.sun_path) { $0.copyBytes(from: path.utf8) }
            socket = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
            var wait = timeval(tv_sec: 5, tv_usec: 0), one: Int32 = 1
            for option in [SO_RCVTIMEO, SO_SNDTIMEO] { setsockopt(socket, SOL_SOCKET, option, &wait, socklen_t(MemoryLayout<timeval>.size)) }
            setsockopt(socket, SOL_SOCKET, SO_NOSIGPIPE, &one, 4) // a closed Discord must not end the app
            let open = withUnsafePointer(to: &place) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.connect(socket, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) } } == 0
            if open, send(0, jsonText(["v": 1, "client_id": Discord.app] as JSON)), answered() { return true }
            hangUp()
        }
        return false
    }
    private func send(_ kind: UInt32, _ text: String) -> Bool {
        var frame = Data()
        for number in [kind, UInt32(text.utf8.count)] { withUnsafeBytes(of: number.littleEndian) { frame.append(contentsOf: $0) } }
        frame.append(contentsOf: text.utf8)
        return frame.withUnsafeBytes { write(socket, $0.baseAddress, frame.count) } == frame.count
    }
    private func read(_ count: Int) -> [UInt8]? {
        var got = [UInt8](repeating: 0, count: count), have = 0
        while have < count {
            let n = got.withUnsafeMutableBytes { recv(socket, $0.baseAddress! + have, count - have, 0) }
            if n <= 0 { return nil }
            have += n
        }
        return got
    }
    /** Reads up to the next real message, answering "are you there" on the way. */
    private func answered() -> Bool {
        while let head = read(8) {
            let numbers = [0, 4].map { at in (0..<4).reduce(UInt32(0)) { $0 | UInt32(head[at + $1]) << (8 * UInt32($1)) } }
            guard numbers[1] < 1 << 20, let body = read(Int(numbers[1])) else { return false }
            if numbers[0] == 1 { return true }
            guard numbers[0] == 3, send(4, String(decoding: body, as: UTF8.self)) else { return false }
        }
        return false
    }

    /** Discord refuses the whole status over one text or link it won't take. */
    static func activity(title: String, artist: String, era: String, cover: String, page: String, tracker: String, start: Double, length: Double) -> JSON {
        func fit(_ text: String) -> String { let t = text.split(whereSeparator: \.isWhitespace).joined(separator: " "); return t.utf16.count > 128 ? String(t.prefix(60)) + "…" : t.utf16.count == 1 ? t + "\u{200b}" : t }
        func link(_ url: String, _ most: Int) -> String? { url.hasPrefix("https://") && url.utf8.count <= most && url.utf8.allSatisfy { $0 > 32 && $0 < 127 } ? url : nil }
        var all: JSON = ["type": 2, "details": fit(title), "timestamps": length > 0 ? ["start": Int(start), "end": Int(start + length)] : ["start": Int(start)]]
        all["details_url"] = link(page, 256)
        if !artist.isEmpty { all["state"] = fit(artist); all["state_url"] = link(tracker, 256) }
        if let cover = link(cover, 256) { // Discord fetches the picture itself, so it has to be on the open internet
            var art: JSON = ["large_image": cover]
            if !era.isEmpty { art["large_text"] = fit(era) }
            art["large_url"] = link(page, 256)
            all["assets"] = art
        }
        let buttons = [("Play this song", page), ("Open the tracker", tracker)].compactMap { label, url in link(url, 512).map { ["label": label, "url": $0] } }
        all["buttons"] = buttons.isEmpty ? [["label": "Open Tracker Player", "url": Site.home]] : buttons
        return all
    }
}
