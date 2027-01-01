import Foundation

/**
 Edited songs follow an account: only the parts, never the sound. Every device cuts its own. The same rules as the site's edits.js.
 `changed` is when an edit was made here, in seconds; 0 once the account has it, and nil for one from before edits followed an account.
 */
public struct EditSync {
    public struct Mine { public var link: String, edit: SongEdit, changed: Double?
        public init(link: String, edit: SongEdit, changed: Double?) { self.link = link; self.edit = edit; self.changed = changed } }
    public struct Gone: Equatable, Sendable { public let link: String, changed: Double
        public init(link: String, changed: Double) { self.link = link; self.changed = changed } }
    /** What the account holds for a song. Without an edit the whole song plays again. */
    public struct Theirs { public let key, link: String, edit: SongEdit?
        public init(key: String, link: String, edit: SongEdit?) { self.key = key; self.link = link; self.edit = edit } }

    /** What this device has to tell. On the `first` meeting with an account that is everything. */
    public static func outgoing(_ mine: [String: Mine], _ gone: [String: Gone], first: Bool, now: Double) -> [JSON] {
        mine.filter { !$0.value.link.isEmpty && (first || $0.value.changed != 0) }.map { key, one in
            let raw = parseJSON(one.edit.text) as? JSON, changed = one.changed ?? 0
            return ["key": key, "link": one.link, "parts": raw?["parts"] ?? NSNull(), "length": one.edit.length, "age": changed > 0 ? max(now - changed, 0) * 1000 : NSNull()] as JSON
        } + gone.map { ["key": $0.key, "link": $0.value.link, "parts": NSNull(), "age": max(now - $0.value.changed, 0) * 1000] as JSON }
    }
    /** Nil when this is not the answer: then nothing counts as sent. */
    public static func answer(_ json: JSON) -> [Theirs]? {
        (json["edits"] as? [JSON])?.compactMap { one in
            let edit = SongEdit(jsonText(["parts": one["parts"] ?? NSNull(), "length": one["length"] ?? 0] as JSON))
            return one.text("key").isEmpty || edit == nil && !(one["parts"] is NSNull) ? nil : Theirs(key: one.text("key"), link: one.text("link"), edit: edit)
        }
    }
    /** Whether this still has to be done here. What was changed here and not sent yet goes first. */
    public static func isNew(_ theirs: Theirs, _ mine: Mine?, _ gone: Gone?) -> Bool {
        if gone != nil || (mine?.changed ?? 0) > 0 { return false }
        guard let edit = theirs.edit else { return mine != nil }
        return mine.map { !$0.edit.sounds(like: edit) } ?? true
    }
}
