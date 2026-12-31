import Foundation

public struct TitlePart: Identifiable, Sendable { public let id, label, note: String; public let on: Bool }
public let titleParts = [
    TitlePart(id: "feat", label: "Features", note: "(feat. Artist)", on: true),
    TitlePart(id: "with", label: "With", note: "(with Artist)", on: true),
    TitlePart(id: "version", label: "Version number", note: "[V2]", on: true),
    TitlePart(id: "tag", label: "Other tags", note: "[Clean], [Demo]", on: true),
    TitlePart(id: "lead", label: "Artist in front", note: "Artist - Title, on other people's songs", on: true),
    TitlePart(id: "prod", label: "Producers", note: "(prod. Producer)", on: false),
    TitlePart(id: "ref", label: "Reference artist", note: "(ref. Artist)", on: false),
    TitlePart(id: "alt", label: "Other names", note: "(Alternate title)", on: false),
    TitlePart(id: "lists", label: "Use in song lists too", note: "Off: lists show everything the tracker says", on: false),
]

public struct TitleRules: Equatable, Sendable {
    public var on: [String: Bool], hideEmoji: Bool
    public init(on: [String: Bool] = Dictionary(uniqueKeysWithValues: titleParts.map { ($0.id, $0.on) }), hideEmoji: Bool = false) { self.on = on; self.hideEmoji = hideEmoji }
    public func shown(_ id: String) -> Bool { on[id] == true }
}

private func isSymbol(_ scalar: Unicode.Scalar) -> Bool {
    if scalar.properties.generalCategory == .otherSymbol { return true }
    switch scalar.value {
    case 0x2190...0x21FF, 0x25A0...0x25FF, 0x2B00...0x2BFF, 0xFE00...0xFE0F, 0xE000...0xF8FF, 0x1F000...0x1F0FF, 0x1F1E6...0x1F1FF, 0x1F200...0x1FAFF, 0xE0100...0xE01EF,
         0x200D, 0x20E3, 0x203C, 0x2049, 0x2139, 0x3030: return true
    default: return false
    }
}

private let keycap = Pattern("[0-9#*]\\uFE0F?\\u20E3")
private let twoSpaces = Pattern("\(S){2,}")
private let leadingDash = Pattern("^(?:\(S)|[\\-–—•|:,])+")

public func stripEmoji(_ text: String) -> String {
    var kept = String.UnicodeScalarView()
    kept.append(contentsOf: keycap.replace(text, "").unicodeScalars.filter { !isSymbol($0) })
    let clean = leadingDash.replace(twoSpaces.replace(String(kept), " ").trimmed, "").trimmed
    return clean.isEmpty ? text : clean
}

private let creditLine = Pattern("^([(\\[℗]|feat|ft\\.|prod)", ignoreCase: true)

/** The title, and the credit lines the tracker writes under it. */
func splitSongName(_ song: Song) -> (title: String, credits: String) {
    let lines = song.name.lines.map(\.trimmed).filter { !$0.isEmpty }
    var end = 1
    while end < lines.count, !creditLine.matches(lines[end]) { end += 1 }
    return (lines.prefix(end).joined(separator: " "), lines.dropFirst(end).joined(separator: "\n"))
}

private func bracketPieces(_ text: String) -> [String] {
    let chars = Array(text.unicodeScalars)
    func piece(_ range: Range<Int>) -> String { var view = String.UnicodeScalarView(); view.append(contentsOf: chars[range]); return String(view) }
    var pieces: [String] = [], from = 0, i = 0
    while i < chars.count {
        if chars[i] == "(" || chars[i] == "[" {
            var depth = 0, close = i
            while close < chars.count {
                if chars[close] == "(" || chars[close] == "[" { depth += 1 }
                else if chars[close] == ")" || chars[close] == "]" { depth -= 1; if depth == 0 { break } }
                close += 1
            }
            if close < chars.count { // otherwise it is never closed, so it is just text
                if i > from { pieces.append(piece(from..<i)) }
                pieces.append(piece(i..<close + 1))
                from = close + 1
                i = close
            }
        }
        i += 1
    }
    if from < chars.count { pieces.append(piece(from..<chars.count)) }
    return pieces
}

private struct Piece { let id, text: String }
private let creditKinds: [(id: String, word: String, pattern: Pattern)] = [
    ("feat", "feat.", Pattern("^(?:feat(?:uring|\\.)?|ft\\.?) (.+)$", ignoreCase: true)),
    ("with", "with", Pattern("^(?:with|w/|[Cc]ollaboration with) ?(?<=[ /])(.+)$")),
    ("prod", "prod.", Pattern("^prod(?:uced by|\\.)? (.+)$", ignoreCase: true)),
    ("ref", "ref.", Pattern("^ref\\. ?(.+)$", ignoreCase: true)),
]
private func readCredit(_ text: String) -> Piece? {
    let inner = SPACES.replace(text, " ").trimmed
    for kind in creditKinds { if let found = kind.pattern.groups(inner) { return Piece(id: kind.id, text: "(\(kind.word) \(found[1]))") } }
    return nil
}

private let versionTag = Pattern("^\(S)*v\(S)?[\\d?]", ignoreCase: true)
private let bareCredit = Pattern("^(.*\\S)\(S)+((?:feat\\.|ft\\.|prod\\.)\(S)*\\S.*)$", ignoreCase: true)
private func bracketed(_ text: String) -> Bool {
    let chars = text.unicodeScalars
    return chars.count > 1 && (chars.first == "(" || chars.first == "[") && (chars.last == ")" || chars.last == "]")
}
private func inside(_ text: String) -> String { String(String.UnicodeScalarView(text.unicodeScalars.dropFirst().dropLast())) }

private func titlePieces(_ song: Song) -> [Piece] {
    let (heading, credits) = splitSongName(song)
    var parts: [Piece] = []
    for piece in bracketPieces(heading) {
        let boxed = bracketed(piece), inner = boxed ? inside(piece) : ""
        if boxed, versionTag.matches(inner) { parts.append(Piece(id: "version", text: piece)) }
        else if boxed, let credit = readCredit(inner) { parts.append(credit) }
        else if boxed, piece.unicodeScalars.first == "[" { parts.append(Piece(id: "tag", text: piece)) }
        else if let bare = bareCredit.groups(piece) { parts += [Piece(id: "title", text: bare[1]), readCredit(bare[2]) ?? Piece(id: "title", text: bare[2])] }
        else { parts.append(Piece(id: "title", text: piece)) }
    }
    for piece in bracketPieces(credits) {
        if bracketed(piece) {
            let inner = inside(piece)
            parts.append(readCredit(inner) ?? Piece(id: "alt", text: "(\(SPACES.replace(inner, " ").trimmed))"))
        } else {
            for line in piece.lines.map(\.trimmed) where !line.isEmpty {
                var bare = line
                if bare.hasPrefix("(") { bare.removeFirst() }
                if bare.hasSuffix(")") { bare.removeLast() }
                parts.append(readCredit(bare) ?? Piece(id: "other", text: line))
            }
        }
    }
    return parts
}

private let leadArtist = Pattern("^[^(\\[]+?\(S)+[-–—]\(S)+(?=\\S)")
private let creditIds: Set = ["feat", "with", "prod", "ref", "alt"]
private func shownText(_ text: String, _ rules: TitleRules) -> String { rules.hideEmoji ? stripEmoji(text) : text }

/** For narrow places: when the title is long, its producers go on a line of their own. */
public func splitHeading(_ song: Song, _ rules: TitleRules) -> (title: String, producers: String) {
    let title = songHeading(song, rules)
    let producers = titlePieces(song).filter { $0.id == "prod" }.map { shownText(inside($0.text), rules) }.joined(separator: ", ")
    if !rules.shown("prod") || producers.isEmpty || title.utf16.count <= 30 { return (title, "") }
    var without = rules
    without.on["prod"] = false
    return (songHeading(song, without), producers)
}

public func songHeading(_ song: Song, _ rules: TitleRules) -> String {
    var title = SPACES.replace(titlePieces(song).filter { $0.id == "title" || rules.shown($0.id) }.map(\.text).joined(separator: " "), " ").trimmed
    if !rules.shown("lead") {
        let chars = title.unicodeScalars
        let mark = chars.firstIndex { !isSymbol($0) && !$0.properties.isWhitespace } ?? chars.endIndex
        title = String(chars[..<mark]) + leadArtist.replace(String(chars[mark...]), "")
    }
    return shownText(title.isEmpty ? splitSongName(song).title : title, rules)
}

/** What the heading leaves out, one credit a line. */
public func songCredits(_ song: Song, _ rules: TitleRules) -> String {
    titlePieces(song).filter { $0.id == "other" || creditIds.contains($0.id) && !rules.shown($0.id) }.map { shownText($0.text, rules) }.joined(separator: "\n")
}

/** Two lines for lists: what the tracker says, or the short heading when that setting is on. */
public func listTitle(_ song: Song, _ rules: TitleRules) -> (title: String, credits: String) {
    if rules.shown("lists") { return (songHeading(song, rules), "") }
    let (title, rest) = splitSongName(song)
    return (shownText(title, rules), shownText(rest.replacingOccurrences(of: "\n", with: " "), rules))
}

private let producer = Pattern(#"\((prod\.[^)]*)\)\s*$"#, ignoreCase: true)
/** The tags a saved file gets: the title as people set it up under Song titles, and the producer line. The server names the file after the title. */
public func fileTags(_ song: Song, _ rules: TitleRules) -> (title: String, comment: String) {
    let title = songHeading(song, rules)
    return (title.isEmpty ? "song" : title, producer.groups(stripEmoji(song.name).trimmed)?[1].trimmed ?? "")
}
