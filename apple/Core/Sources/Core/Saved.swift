import Foundation

/**
 Settings and playlists under the same names, and in the same form, as the site keeps them.
 Names the app has no use for are kept too: an account's data is saved as one piece, so leaving one out would erase it everywhere.
 */
public enum Saved {
    private static let syncedName = Pattern("^tracker(Playlists(:[a-z0-9_-]{1,64})?|HideSnippets|HidePartial|HideReleased|HideEmoji|TitleParts|ShowUnavailable|SeparateData|ArtistOrder|MixArtists|CustomArtists|HiddenArtists|DefaultArtist)$")
    public static func synced(_ key: String) -> Bool { syncedName.matches(key) }

    /** What this device and the account should both hold. The `first` login on a device keeps both sides' playlists. */
    public static func combine(account: [String: String], device: [String: String], unsent: Set<String>, first: Bool, agreed: [String: String] = [:]) -> [String: String] {
        var result = first ? device.merging(account) { $1 } : account
        for (key, value) in device {
            let changed = unsent.contains(key)
            if key.hasPrefix("trackerPlaylists"), let theirs = account[key], first || changed { result[key] = first ? mergePlaylists(theirs, value) : bothChanges(device: value, account: theirs, agreed: agreed[key] ?? "[]") }
            else if !first, changed { result[key] = value }
        }
        if !first { for key in unsent where device[key] == nil { result[key] = nil } }
        return result
    }

    /** This device's changes and the account's since they last agreed. A playlist changed on one side and deleted on the other is kept. */
    public static func bothChanges(device: String, account: String, agreed: String) -> String {
        func list(_ text: String) -> [JSON] { parseJSON(text) as? [JSON] ?? [] }
        func same(_ a: JSON, _ b: JSON?) -> Bool {
            func plain(_ one: JSON) -> Data? { try? JSONSerialization.data(withJSONObject: one, options: .sortedKeys) }
            return b.map { plain(a) == plain($0) } ?? false
        }
        let mine = list(device), theirs = list(account), before = list(agreed)
        func find(_ id: String, _ all: [JSON]) -> JSON? { all.first { $0.text("id") == id } }
        let kept = mine.compactMap { one in same(one, find(one.text("id"), before)) ? find(one.text("id"), theirs) : one } // changed or deleted elsewhere
        let added = theirs.filter { one in find(one.text("id"), mine) == nil && !same(one, find(one.text("id"), before)) }
        return jsonText(kept + added)
    }

    /** All of `main`, plus the playlists only `other` has. */
    public static func mergePlaylists(_ main: String, _ other: String) -> String {
        let mine = parseJSON(main) as? [JSON] ?? []
        let ids = Set(mine.map { $0.text("id") }), names = Set(mine.map { $0.text("name").lowercased() })
        let added = (parseJSON(other) as? [JSON] ?? []).filter { !$0.text("id").isEmpty && !ids.contains($0.text("id")) && !names.contains($0.text("name").lowercased()) }
        return added.isEmpty && !mine.isEmpty ? main : jsonText(mine + added)
    }
}
