import Foundation

/** One row of a tracker. `raw` is the row exactly as the site sent it, so saved playlists lose nothing. */
public final class Song: Hashable, Identifiable, @unchecked Sendable {
    public let raw: JSON
    public let name, era, artist, artistName, section, date, notes, length, type, quality, availableLength, link, originalLink, trackerCellLink, cover, pillowsId, key: String
    /** `isOut`: a leaked version of a song that has come out. */
    public let streamingOnly, onAlbum, isOut: Bool
    public let eraYear: Int
    /** Why there is nothing to play, or "" when there is. */
    public let unavailable: String
    public var id: String { key }
    public var portion: String { (availableLength.isEmpty ? type : availableLength).trimmed }

    public init(_ raw: JSON) {
        self.raw = raw
        func text(_ key: String) -> String { raw[key] as? String ?? raw.text(key) }
        name = text("name"); era = text("era"); artist = text("artist"); artistName = text("artistName"); section = text("section"); date = text("date")
        notes = text("notes"); length = text("length"); type = text("type"); quality = text("quality"); availableLength = text("availableLength")
        link = text("link"); originalLink = text("originalLink"); trackerCellLink = text("trackerCellLink"); cover = text("cover"); pillowsId = text("pillowsId")
        streamingOnly = raw["streamingOnly"] as? Bool ?? false
        onAlbum = raw["onAlbum"] as? Bool ?? false
        isOut = raw["isOut"] as? Bool ?? false
        eraYear = raw["eraYear"] as? Int ?? 0
        key = "\(artist)|\(section)|\(era)|\(name)|\(originalLink.isEmpty ? link : originalLink)"
        let portion = (availableLength.isEmpty ? type : availableLength).trimmed
        unavailable = Song.unplayable.contains(portion.lowercased()) ? portion
            : Song.unplayable.contains(quality.trimmed.lowercased()) ? quality.trimmed
            : originalLink.range(of: "krakenfiles.com", options: .caseInsensitive) != nil || originalLink.range(of: "music.froste.lol", options: .caseInsensitive) != nil ? "Unplayable Link"
            : streamingOnly ? "Streaming Only" : ""
    }
    public static func == (a: Song, b: Song) -> Bool { a === b || a.key == b.key }
    public func hash(into hasher: inout Hasher) { hasher.combine(key) }
    private static let unplayable: Set = ["not available", "confirmed", "rumored", "conflicting sources"]

    public static func list(_ text: String?) -> [Song] { (parseJSON(text) as? [JSON] ?? []).map(Song.init) }
}

public struct ShowRules: Equatable, Sendable {
    public var hideSnippets, hidePartial, showUnavailable, hideReleased: Bool
    public init(hideSnippets: Bool = false, hidePartial: Bool = false, showUnavailable: Bool = false, hideReleased: Bool = false) {
        self.hideSnippets = hideSnippets; self.hidePartial = hidePartial; self.showUnavailable = showUnavailable; self.hideReleased = hideReleased
    }
    private func hidden(_ song: Song) -> Bool {
        if hideReleased && song.isOut { return true }
        if !hideSnippets && !hidePartial { return false }
        let portion = song.portion.lowercased()
        return hideSnippets && portion.contains("snippet") || hidePartial && portion.contains("partial")
    }
    public func playable(_ song: Song) -> Bool { song.unavailable.isEmpty && !hidden(song) }
    public func visible(_ songs: [Song]) -> [Song] { songs.filter { !hidden($0) && (showUnavailable || $0.unavailable.isEmpty || $0.streamingOnly) } }
}

public struct Era: Identifiable, Sendable {
    public let name: String, songs: [Song], year: Int, count: Int
    public var id: String { name }
    public var more: Int { songs.count - count }
    public var countText: String { "\(count) \(count == 1 ? "song" : "songs")" }
    init(name: String, songs: [Song]) {
        self.name = name; self.songs = songs
        year = songs.first { $0.eraYear != 0 }?.eraYear ?? 0
        let album = songs.count { $0.onAlbum }
        count = album > 0 ? album : songs.count
    }
}

/** Sorting inside an era. Songs that come out equal keep the tracker's own order, and playing the era in order follows what the list shows. */
public enum EraSort: String, CaseIterable, Sendable {
    case tracker, leak, quality, length, name
    public var label: String { switch self { case .tracker: "Tracker order"; case .leak: "By leak type"; case .quality: "By quality"; case .length: "Longest first"; case .name: "A to Z" } }
    private static let leaks = ["og file", "full", "tagged", "edited", "stem", "partial", "vocals", "beat", "snippet"]
    private static let qualities = ["lossless", "cd", "high", "low", "recording", "performance"]

    public func sorted(_ songs: [Song]) -> [Song] {
        func order<Place>(_ place: (Song) -> Place, _ before: (Place, Place) -> Bool) -> [Song] {
            songs.enumerated().map { (at: $0, song: $1, place: place($1)) }.sorted { before($0.place, $1.place) || (!before($1.place, $0.place) && $0.at < $1.at) }.map(\.song)
        }
        func rank(_ words: [String], _ value: String) -> Int { let value = value.lowercased(); return words.firstIndex(where: value.contains) ?? words.count }
        func leak(_ song: Song) -> Int { rank(Self.leaks, song.portion) }
        func quality(_ song: Song) -> Int { rank(Self.qualities, song.quality) }
        func gone(_ song: Song) -> Int { song.unavailable.isEmpty ? 0 : 1 }
        return switch self {
        case .tracker: songs
        case .leak: order({ (gone($0), leak($0), quality($0)) }, <)
        case .quality: order({ (gone($0), quality($0), leak($0)) }, <)
        case .length: order({ (gone($0), -trackSeconds($0.length)) }, <)
        case .name: order({ searchText($0.name) }, <)
        }
    }
}

public func erasOf(_ visible: [Song]) -> [Era] {
    var order: [String] = [], groups: [String: [Song]] = [:]
    for song in visible where !song.era.isEmpty {
        if groups[song.era] == nil { order.append(song.era) }
        groups[song.era, default: []].append(song)
    }
    return order.map { Era(name: $0, songs: groups[$0]!) }
}

/** Without accents, in small letters; [other] says what becomes of everything that is not a-z or 0-9. */
private func plain(_ text: String, other: (Unicode.Scalar) -> Unicode.Scalar?) -> String {
    var out = String.UnicodeScalarView()
    for scalar in text.decomposedStringWithCanonicalMapping.lowercased().unicodeScalars where !(0x300...0x36f).contains(scalar.value) {
        switch scalar.value {
        case 0x30...0x39, 0x61...0x7a: out.append(scalar)
        default: if let kept = other(scalar), kept != " " || out.last != " " { out.append(kept) }
        }
    }
    return String(out).trimmed
}
func searchText(_ text: String) -> String { plain(text) { $0 == "'" || $0 == "’" ? nil : " " } }
func looseEraName(_ era: String) -> String { plain(era) { _ in nil } }
func normalEraName(_ era: String) -> String { plain(era) { $0.properties.isWhitespace || $0 == "\u{feff}" ? " " : $0 } }

/** What search looks through, worked out once because search runs on every letter typed. */
public final class SearchIndex: @unchecked Sendable {
    private let rows: [(song: Song, name: String, era: String, all: String)]
    public init(_ songs: [Song]) {
        rows = songs.map { let name = searchText($0.name), era = searchText($0.era); return ($0, name, era, "\(name) \(era) \(searchText($0.notes))") }
    }
    public func find(_ query: String) -> [Song] {
        let words = searchText(query).components(separatedBy: " ").filter { !$0.isEmpty }
        guard let first = words.first else { return rows.map(\.song) }
        func has(_ text: String) -> Bool { words.allSatisfy { text.range(of: $0, options: .literal) != nil } }
        return rows.enumerated().compactMap { i, row -> (Int, Int, Song)? in
            guard has(row.all) else { return nil }
            return ((has(row.name) ? 10 : 0) + (row.name.hasPrefix(first) ? 4 : 0) + (has(row.era) ? 3 : 0), i, row.song)
        }.sorted { ($1.0, $0.1) < ($0.0, $1.1) }.map(\.2)
    }
}

/** Names and links in the order the site wrote them: the first of two alike names counts. */
public struct Links: Sendable {
    public let all: [String: String]
    let names: [String]
    public init(_ value: Any?, writtenIn text: String) {
        let links = (value as? JSON ?? [:]).compactMapValues { ($0 as? String).flatMap { $0.isEmpty ? nil : $0 } }
        all = links
        names = links.keys.map { ($0, (text as NSString).range(of: jsonText($0) + ":", options: .literal).location) }.sorted { ($0.1, $0.0) < ($1.1, $1.0) }.map(\.0)
    }
    public init() { all = [:]; names = [] }
}

/** Era pictures of one tracker: `found` by the site, `hand` picked by a person (which win). */
public struct Covers: Sendable {
    private let all, byHand, normal, loose: [String: String]
    public init(found: Links, hand: Links) {
        let all = found.all.merging(hand.all) { $1 }
        let names = found.names + hand.names.filter { found.all[$0] == nil }
        self.all = all
        byHand = Dictionary(hand.names.map { (looseEraName($0), hand.all[$0]!) }) { first, _ in first }
        normal = Dictionary(names.map { (normalEraName($0), all[$0]!) }) { first, _ in first }
        loose = Dictionary(names.map { (looseEraName($0), all[$0]!) }) { first, _ in first }
    }
    public func of(_ era: String, _ song: Song?) -> String {
        let squeezed = looseEraName(era)
        let own = song.map { $0.cover.trimmed }.flatMap { $0.hasPrefix("http") ? $0 : nil }
        let url = (squeezed.isEmpty ? nil : byHand[squeezed]) ?? all[era] ?? normal[normalEraName(era)] ?? (squeezed.isEmpty ? nil : loose[squeezed]) ?? own ?? ""
        return Covers.oldAppleArt.replace(url, "https://is1-ssl.mzstatic.com/image/thumb/$1/600x600bb.jpg")
    }
    private static let oldAppleArt = Pattern(#"^https?://a\d+\.mzstatic\.com/(?:[a-z]{2}/)?r\d+/(?:\d+/)?(Music\d*/v4/.+/[^/?#]+\.(?:jpe?g|png))$"#, ignoreCase: true)
}

/** The same cover, sharp enough for the player and the lyrics page. Lists keep the light one. */
public func largeCover(_ url: String) -> String {
    if url.hasPrefix("/sheet-image?") { return url + "&large=1" }
    return url.hasSuffix("/600x600bb.jpg") ? url.dropLast(14) + "/1200x1200bb.jpg" : url
}

private let versionAtEnd = Pattern(#"\s*\[V\d+]\s*$"#, ignoreCase: true)
public func movingCover(_ covers: Links, _ era: String) -> String {
    let wanted = looseEraName(era)
    if wanted.isEmpty { return "" }
    let name = covers.names.first { looseEraName($0) == wanted } ?? covers.names.first { looseEraName(versionAtEnd.replace($0, "")) == wanted }
    return name.flatMap { covers.all[$0] } ?? ""
}
