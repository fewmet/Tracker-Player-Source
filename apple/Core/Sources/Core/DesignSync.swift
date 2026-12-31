import Foundation

// How a design follows an account: the same rules as "follow the account" in the site's customize.js.

/** What this device knows of the account's design. Saved together with the design itself. */
public struct DesignSync: Codable, Equatable, Sendable {
    /** Whose account this device last matched, and which of its saved designs it has. */
    public var user = "", rev = 0
    /** When something was changed here that the account doesn't have yet (in milliseconds), or 0. */
    public var changed = 0.0
    /** The saved themes both had, to tell a deleted one from a new one. */
    public var mine: [String] = []
    public init(user: String = "", rev: Int = 0, changed: Double = 0, mine: [String] = []) { self.user = user; self.rev = rev; self.changed = changed; self.mine = mine }
}
/** The lyrics settings that travel with a design. One that the account doesn't say stays as it is here. */
public struct DesignLyrics: Codable, Equatable, Sendable {
    public var cover: Bool?, size: String?, shimmer: Bool?, sparks: Bool?
    public init(cover: Bool?, size: String?, shimmer: Bool?, sparks: Bool?) { self.cover = cover; self.size = size; self.shimmer = shimmer; self.sparks = sparks }
    init(_ raw: JSON) {
        func on(_ key: String) -> Bool? { (raw[key] as? NSNumber).flatMap { isBool($0) ? $0.boolValue : nil } }
        self.init(cover: on("cover"), size: (raw["size"] as? String).map { ["small", "medium", "large"].contains($0) ? $0 : "medium" }, shimmer: on("shimmer"), sparks: on("sparks"))
    }
}
/** true and 1 are both numbers to Foundation. */
private func isBool(_ value: NSNumber) -> Bool { String(cString: value.objCType) == String(cString: NSNumber(value: true).objCType) }

/** What the account answered. `rev` 0 means that it has no design yet; `design` is nil when this device already has that one. */
public struct DesignReply: Sendable {
    public let rev: Int, age: Double, design: DesignState?, lyrics: DesignLyrics?
    public init?(_ text: String) {
        guard let raw = parseJSON(text) as? JSON, let rev = raw["rev"] as? NSNumber else { return nil }
        let found = raw["design"] as? JSON
        self.rev = rev.intValue; age = (raw["age"] as? NSNumber)?.doubleValue ?? 0
        design = found.map(Design.shared.clean); lyrics = (found?["lyrics"] as? JSON).map(DesignLyrics.init)
    }
}
public struct DesignMeeting: Sendable { public let state: DesignState, sync: DesignSync, lyrics: DesignLyrics?, send: Bool }

public let designLimit = 6 * 1024 * 1024 // the server's limit too
/** What goes to the account, and how large the design in it is. */
public func designUpload(_ state: DesignState, _ lyrics: DesignLyrics, _ sync: DesignSync, now: Double) -> (text: String, size: Int) {
    var design = (try? JSONSerialization.jsonObject(with: JSONEncoder().encode(state))) as? JSON ?? [:]
    design["lyrics"] = ["cover": lyrics.cover ?? true, "size": lyrics.size ?? "medium", "shimmer": lyrics.shimmer ?? true, "sparks": lyrics.sparks ?? true] as JSON
    let text = jsonText(design)
    return ("{\"design\":\(text),\"rev\":\(sync.rev),\"age\":\(Int(max(now - sync.changed, 0)))}", text.utf8.count)
}

/** A design as it is kept on this device, with what is known of the account's in the same file. */
public func designFile(_ state: DesignState, _ sync: DesignSync) throws -> Data {
    struct File: Encodable {
        let state: DesignState, sync: DesignSync
        enum Key: CodingKey { case sync }
        func encode(to encoder: any Encoder) throws { try state.encode(to: encoder); var more = encoder.container(keyedBy: Key.self); try more.encode(sync, forKey: .sync) }
    }
    return try JSONEncoder().encode(File(state: state, sync: sync))
}
public func designSync(inFile raw: Any) -> DesignSync {
    ((raw as? JSON)?["sync"] as? JSON).flatMap { try? JSONDecoder().decode(DesignSync.self, from: JSONSerialization.data(withJSONObject: $0)) } ?? DesignSync()
}
public func tooBig(_ size: Int) -> String {
    "Your design is \(String(format: "%.1f", Double(size) / 1_048_576)) MB, and an account holds \(designLimit / 1_048_576) MB. It stays on this device only until you remove a picture or a saved theme."
}
extension DesignSync {
    /** After the account took `state`, sent when this was `at`. What was changed here since then still has to go. */
    public func sent(_ state: DesignState, at: DesignSync, rev: Int) -> DesignSync {
        DesignSync(user: user, rev: rev, changed: changed == at.changed ? 0 : changed, mine: state.mine.map(\.look.id))
    }
}

extension Design {
    // the id and name of a theme don't change how it looks
    private func plain(_ set: DesignSet) -> DesignSet { var set = set; set.look.id = ""; set.look.name = ""; return set }

    private func together(_ win: DesignState, _ lose: DesignState, _ shared: [String], _ now: Double) -> DesignState {
        let a = Set(win.mine.map(\.look.id)), b = Set(lose.mine.map(\.look.id)), before = Set(shared)
        var out = win
        // a theme both had and one side lacks now was deleted there
        out.mine = (win.mine + lose.mine.filter { !a.contains($0.look.id) }).filter { let id = $0.look.id; return !before.contains(id) || a.contains(id) && b.contains(id) }
        let known = [win.set, DesignSet()] + themes.map { DesignSet(look: $0) } + out.mine
        if !known.contains(where: { plain($0) == plain(lose.set) }) {
            var kept = lose.set
            kept.look.id = "mine-\(Int(now))"; kept.look.name = "Before syncing"
            out.mine.append(kept)
        }
        return out
    }

    /**
     The newest change wins, and a design that loses is added to the saved themes. On a device's first login the account's wins,
     unless that is still the normal look and this device has a design.
     */
    public func meet(_ state: DesignState, _ sync: DesignSync, user: String, hasLyrics: Bool, _ reply: DesignReply, now: Double) -> DesignMeeting {
        let known = sync.user == user
        guard let theirs = reply.design else {
            let send = known ? sync.changed != 0 : reply.rev == 0 && (state != DesignState() || hasLyrics)
            return DesignMeeting(state: state, sync: DesignSync(user: user, rev: reply.rev, changed: known ? sync.changed : send ? now : 0, mine: known ? sync.mine : []), lyrics: nil, send: send)
        }
        let empty = plain(DesignSet())
        let first = !known && plain(theirs.set) == empty && plain(state.set) != empty
        let newer = first || known && sync.changed != 0 && now - sync.changed < reply.age
        let mixed = known && sync.changed == 0 ? theirs : together(newer ? state : theirs, newer ? theirs : state, known ? sync.mine : [], now)
        let send = newer || mixed != theirs
        let changed = !send ? 0 : !newer ? now - reply.age : sync.changed != 0 ? sync.changed : now
        return DesignMeeting(state: mixed, sync: DesignSync(user: user, rev: reply.rev, changed: changed, mine: theirs.mine.map(\.look.id)), lyrics: newer && !(first && !hasLyrics) ? nil : reply.lyrics, send: send)
    }
}
