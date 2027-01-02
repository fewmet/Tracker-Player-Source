import Foundation

public struct LyricLine { public var t: Double; public let text: String }
public struct Adlib { public let text: String; public var t: Double; public var after: Int? }
public struct LyricRow {
    public var t: Double
    public let sung: Double, main: String
    public var adlibs: [Adlib]
    public var words: [Double]?
    public var end = 0.0
    /** The words of the row, kept so following them costs nothing. */
    public let texts: [String]
    init(t: Double, sung: Double, main: String, adlibs: [Adlib]) {
        self.t = t; self.sung = sung; self.main = main; self.adlibs = adlibs
        texts = main.components(separatedBy: " ")
    }
}
/** [sure] is for words of timed lyrics, where only lines have a known moment: 2 opens a line, 1 is early in a line sung at a normal pace, 0 later in one, -1 can be anywhere. */
public struct Heard { let word: String, from: Int, to: Int; var sure = 0 }
public struct LrcVersion { let duration: Double, lrc: String }

private let bracket = Pattern(#"\([^()]*(?:\)|$)"#)
private let closedBracket = Pattern(#"\([^()]*\)"#)
private let somethingInside = Pattern(#"[^()\s]"#)
private let spaceBeforeMark = Pattern(#" (?=[,.!?;:])"#)
private let leadingMarks = Pattern(#"^[\s,.;:]+"#)

/** Pulls the (ad-libs) out of a line. */
private func splitAdlibs(_ text: String) -> (main: String, adlibs: [(text: String, at: Double, after: Int)]) {
    let whole = text as NSString
    let adlibs = bracket.ranges(text).compactMap { range -> (String, Double, Int)? in
        let found = whole.substring(with: range)
        guard somethingInside.matches(found) else { return nil }
        let before = closedBracket.replace(whole.substring(to: range.location), " ").trimmed
        return (found, Double(range.location) / Double(whole.length), before.isEmpty ? 0 : SPACES.replace(before, " ").components(separatedBy: " ").count)
    }
    let main = leadingMarks.replace(spaceBeforeMark.replace(SPACES.replace(bracket.replace(text, " "), " "), ""), "").trimmed
    return (main, adlibs)
}

func lyricRows(_ lines: [LyricLine]) -> [LyricRow] {
    var rows: [LyricRow] = [], before = false
    for (i, line) in lines.enumerated() {
        let (main, adlibs) = splitAdlibs(line.text)
        let next = i + 1 < lines.count ? lines[i + 1].t : .infinity
        let sung = min(next - line.t, 0.3 + Double(line.text.units) * 0.065)
        let timed = adlibs.map { Adlib(text: $0.text, t: line.t + $0.at * sung, after: $0.after) }
        if main.isEmpty, !timed.isEmpty, before { rows[rows.count - 1].adlibs += timed.map { Adlib(text: $0.text, t: $0.t, after: nil) } }
        else { rows.append(LyricRow(t: line.t, sung: sung, main: main, adlibs: timed)); before = !main.isEmpty }
        if main.isEmpty { before = false }
    }
    return rows
}

private let sectionLine = Pattern(#"^\[.*]$"#)
func lyricTextRows(_ text: String) -> [LyricRow] {
    let lines = text.lines.map(\.trimmed).filter { !$0.isEmpty && !sectionLine.matches($0) }
    var rows = lyricRows(lines.enumerated().map { LyricLine(t: Double($0), text: $1) })
    // an ad-lib that had a line to itself comes after every word of the line above
    for i in rows.indices { for a in rows[i].adlibs.indices where rows[i].adlibs[a].after == nil { rows[i].adlibs[a].after = .max } }
    return rows
}

private func alike(_ a: [UInt16], _ b: [UInt16]) -> Double {
    if a == b { return a.count > 3 ? 2 : 1.3 }
    if min(a.count, b.count) < 3 { return -1 }
    var row = Array(0...b.count)
    for i in 1...a.count {
        var next = [i]
        next.reserveCapacity(b.count + 1)
        for j in 1...b.count { next.append(min(row[j] + 1, next[j - 1] + 1, row[j - 1] + (a[i - 1] != b[j - 1] ? 1 : 0))) }
        row = next
    }
    let same = 1 - Double(row[b.count]) / Double(max(a.count, b.count))
    return same >= 0.75 ? 1 : same >= 0.6 ? 0.4 : -1
}

private let droppedG = Pattern("in['’](?![a-z])")
private func plainWord(_ word: String) -> [UInt16] {
    var text = word.lowercased().decomposedStringWithCompatibilityMapping
    if let range = droppedG.ranges(text).first { text = (text as NSString).replacingCharacters(in: range, with: "ing") }
    return text.utf16.filter { (0x30...0x39).contains($0) || (0x61...0x7a).contains($0) }
}

/** The heard word for each of the lyrics' words. [part]: only a stretch of the lyrics is sung, so what lies before and after it costs nothing. */
private func findWords(_ words: [String], _ heard: [Heard], part: Bool = false) -> [Heard?] {
    let a = words.map(plainWord), b = heard.map { plainWord($0.word) }
    // every pair of different words is compared once
    func numbered(_ list: [[UInt16]]) -> (ids: [Int], unique: [[UInt16]]) {
        var known: [[UInt16]: Int] = [:], unique: [[UInt16]] = []
        let ids = list.map { word -> Int in
            if let id = known[word] { return id }
            known[word] = unique.count; unique.append(word); return unique.count - 1
        }
        return (ids, unique)
    }
    let (aIds, aWords) = numbered(a), (bIds, bWords) = numbered(b)
    var known = [Double](repeating: .nan, count: aWords.count * bWords.count)
    func like(_ i: Int, _ j: Int) -> Double {
        let x = aIds[i], y = bIds[j], at = x * bWords.count + y
        if known[at].isNaN { known[at] = aWords[x].isEmpty || bWords[y].isEmpty ? -1 : alike(aWords[x], bWords[y]) }
        return known[at]
    }
    let wide = b.count + 1
    var score = [Float](repeating: 0, count: (a.count + 1) * wide), step = [UInt8](repeating: 0, count: score.count)
    for i in 0...a.count { for j in 0...b.count where j > 0 || i > 0 && !part {
        let at = i * wide + j
        let both = i > 0 && j > 0 ? Double(score[at - wide - 1]) + like(i - 1, j - 1) : -.infinity
        let up = i > 0 ? Double(score[at - wide]) - 0.12 : -.infinity
        let left = j > 0 ? Double(score[at - 1]) - 0.12 : -.infinity
        let best = max(both, up, left)
        step[at] = both == best ? 0 : up == best ? 1 : 2
        score[at] = Float(best)
    } }
    var found = [Heard?](repeating: nil, count: a.count), spot = [Int](repeating: 0, count: a.count), i = a.count, j = b.count
    if part { for n in 0..<a.count where score[n * wide + b.count] > score[i * wide + b.count] { i = n } }
    while i > 0, j > 0 {
        let move = step[i * wide + j]
        if move == 0, like(i - 1, j - 1) > 0 { found[i - 1] = heard[j - 1]; spot[i - 1] = j }
        if move != 2 { i -= 1 }
        if move != 1 { j -= 1 }
    }
    // a word only counts when its neighbours were heard around the same time. Slowly sung words
    // are far apart in time, but still come right after each other
    return found.indices.map { at in
        guard let hit = found[at] else { return nil }
        let near = (max(at - 4, 0)...min(at + 4, found.count - 1)).filter { o in
            guard o != at, let other = found[o] else { return false }
            let apart = abs(other.from - hit.from), far = abs(o - at)
            return apart <= 35 + 75 * far || abs(spot[o] - spot[at]) <= far + 1 && apart <= 500 * far
        }.count
        return near >= 2 ? hit : nil
    }
}

private func jsRound(_ value: Double) -> Int { Int((value + 0.5).rounded(.down)) }

/** The timed lyrics of the cut nearest in length, as words with a moment each, like the heard ones. */
func timedWords(_ synced: [LrcVersion], _ seconds: Double) -> [Heard] {
    guard let version = synced.enumerated().min(by: { (abs($0.element.duration - seconds), $0.offset) < (abs($1.element.duration - seconds), $1.offset) })?.element else { return [] }
    let rows = lyricRows(parseLrc(version.lrc))
    return rows.indices.flatMap { n -> [Heard] in
        let row = rows[n], words = row.main.isEmpty ? [] : row.main.components(separatedBy: " ")
        let pace = row.sung * 100 / Double(max(words.count, 1))
        let steady = n + 1 < rows.count && rows[n + 1].t - row.t <= row.sung * 1.5
        return words.enumerated().map { i, word in
            Heard(word: word, from: jsRound(row.t * 100 + Double(i) * pace), to: jsRound(row.t * 100 + Double(i + 1) * pace), sure: i == 0 ? 2 : !steady ? -1 : i < 3 ? 1 : 0)
        }
    }
}

/** Lines nobody heard, or that were heard in the wrong place, get their moment from timed lyrics.
    Those may be of another cut: they are moved by as much as the lines around are apart in the two. */
private func fillFromTimed(_ best: inout [Heard?], _ words: [String], _ lineOf: [Int], _ silentLines: [Bool], _ timed: [Heard], _ sure: [Bool]) {
    let hits = findWords(words, timed)
    if keepToLines(&best, hits, lineOf, sure) { return }
    var silent = silentLines
    // how far the timed lyrics have to move at each word, or nil when that isn't clear
    func moves() -> [(both: Bool, by: Int?)] {
        func near(_ order: [Int]) -> [Int?] {
            var last: [Int] = [], at = [Int?](repeating: nil, count: words.count)
            for i in order {
                at[i] = last.count >= 2 ? last.sorted()[last.count / 2] : nil
                if let heard = best[i], let hit = hits[i], hit.sure > 0, !silent[lineOf[i]] { last.append(heard.from - hit.from); if last.count > 3 { last.removeFirst() } }
            }
            return at
        }
        let before = near(Array(words.indices)), after = near(words.indices.reversed())
        return words.indices.map { i in
            guard let a = before[i], let b = after[i] else { return (false, before[i] ?? after[i]) }
            // another move on each side means that one of the two cuts has something extra in between
            return (true, abs(a - b) <= 150 ? jsRound(Double(a + b) / 2) : nil)
        }
    }
    let first = moves()
    let wrong = words.indices.filter { i in
        guard first[i].both, let by = first[i].by, let heard = best[i], let hit = hits[i], hit.sure >= 0 else { return false }
        return abs(heard.from - hit.from - by) > (hit.sure > 0 ? 100 : 150)
    }
    for i in wrong { silent[lineOf[i]] = true }
    let move = moves()

    for i in words.indices where silent[lineOf[i]] { best[i] = nil }
    var next = [Int](repeating: .max, count: words.count), at = Int.max, done = -1
    for i in words.indices.reversed() { next[i] = at; if let hit = best[i] { at = hit.from } }
    for i in words.indices {
        if best[i] == nil, let hit = hits[i], let by = move[i].by, silent[lineOf[i]] || hit.sure == 2 {
            let from = hit.from + by
            if from > done, from < next[i] { best[i] = Heard(word: hit.word, from: from, to: min(hit.to + by, next[i])) }
        }
        if let hit = best[i] { done = hit.from }
    }
}

/** When the timed lyrics run alongside the song from start to end, only moved by one amount, their lines say where a word can be.
    What was heard outside its own line was heard at the wrong moment, unless both listens heard it there (sure). */
private func keepToLines(_ best: inout [Heard?], _ hits: [Heard?], _ lineOf: [Int], _ sure: [Bool]) -> Bool {
    let opens = lineOf.indices.filter { hits[$0]?.sure == 2 && ($0 == 0 || lineOf[$0] != lineOf[$0 - 1]) }
    let apart = opens.compactMap { i in best[i].map { $0.from - hits[i]!.from } }
    func beside(_ one: Int, _ list: [Int]) -> [Int] { list.filter { abs($0 - one) <= 20 } }
    var most: [Int] = []
    for one in apart { let now = beside(one, apart); if now.count > most.count { most = now } }
    if most.count < 6 || Double(most.count) < Double(apart.count) * 0.4 { return false }
    let by = most.sorted()[most.count / 2]
    // lines in a row that agree on another amount: this is another cut, with something added or left out
    if apart.indices.contains(where: { i in abs(apart[i] - by) > 40 && apart.count >= i + 5 && beside(apart[i], Array(apart[i..<i + 5])).count == 5 }) { return false }

    var starts: [Int: Int] = [:], first: [Int: Int] = [:], end: [Int: Int] = [:]
    for i in opens {
        let hit = hits[i]!, at = hit.from + by
        if best[i] == nil || !sure[i] && abs(best[i]!.from - at) > 60 { best[i] = Heard(word: hit.word, from: at, to: hit.to + by) }
        starts[lineOf[i]] = best[i]!.from
    }
    for (i, line) in lineOf.enumerated() { if first[line] == nil { first[line] = i }; end[line] = i + 1 }
    let fast = 12 // nobody sings more words than one in this time
    var done = -1
    for i in best.indices {
        guard let hit = best[i] else { continue }
        let line = lineOf[i], from = starts[line]
        let early = from.map { hit.from < $0 + (i - first[line]!) * fast } ?? false, late = starts[line + 1].map { hit.from > $0 - (end[line]! - i) * fast } ?? false
        let opener = i == first[line] && from != nil
        if hit.from < done || !opener && !sure[i] && (early || late) { best[i] = nil } else { done = hit.from }
    }
    return true
}

/** How long a word takes in this song, with the breaths between lines. In hundredths of a second. */
private func paceOf(_ hits: [Heard?]) -> Double {
    var time = 0, words = 0, last: (i: Int, from: Int)?
    for (i, hit) in hits.enumerated() {
        guard let hit else { continue }
        if let last, hit.from - last.from <= 300 + 60 * (i - last.i) { time += hit.from - last.from; words += i - last.i }
        last = (i, hit.from)
    }
    return words < 20 ? 30 : min(max(Double(time) / Double(words), 15), 60)
}

/** The listener can miss a whole verse that is sung. Words it did not hear count as missed, not as left out of the song, when there is time to sing them and hardly anything else was heard in that time. */
private func missedThere(_ size: Int, _ from: Int, _ to: Int, _ ears: [[Heard]], _ pace: Double) -> Bool {
    Double(size) * pace * 0.8 <= Double(to - from) && ears.allSatisfy { heard in Double(heard.filter { $0.from >= from && $0.to <= to }.count) < Double(size) * 0.4 }
}

/** A word or two heard by chance can leave the lines beside them no time at all: then those are not heard either. */
private func dropChance(_ best: inout [Heard?]) {
    func after(_ n: Int) -> Int { n < best.count ? best[n...].firstIndex { $0 != nil } ?? best.count : best.count }
    func room(_ a: Int, _ b: Int) -> Double { Double(best[b]!.from - (a < 0 ? 0 : best[a]!.to)) / Double(b - a - 1) }
    var i = 0
    while i < best.count {
        if best[i] != nil { i += 1; continue }
        var from = i - 1, to = after(i), chance: [Int] = []
        let size = to - i, next = to
        while size >= 4, from >= 0, to < best.count, chance.count < 8, room(from, to) < 8 {
            let a = best[..<from].lastIndex { $0 != nil } ?? -1, b = after(to + 1)
            if b == best.count || room(a, to) >= room(from, b) { chance.append(from); from = a } else { chance.append(to); to = b }
        }
        if !chance.isEmpty, room(from, to) >= 8 { for one in chance { best[one] = nil } }
        i = max(next, to) + 1
    }
}

/** When each word of each line is sung (hundredths of a second, last one is the line's end), or nil when the lyrics are not what is sung. */
func lyricTimesByEar(_ lines: [String], _ ears: [[Heard]], timed: [Heard] = []) -> [[Int]]? {
    let split = lines.map { $0.isEmpty ? [] : $0.components(separatedBy: " ") }
    let words = split.flatMap { $0 }
    let lineOf = split.enumerated().flatMap { i, line in line.map { _ in i } }
    let ranked = ears.map { findWords(words, $0) }.enumerated().sorted { a, b in
        let x = a.element.filter { $0 != nil }.count, y = b.element.filter { $0 != nil }.count
        return x == y ? a.offset < b.offset : x > y
    }.map(\.element)
    guard var best = ranked.first else { return nil }
    let sure = words.indices.map { i in ranked.count > 1 && best[i] != nil && ranked[1][i] != nil && abs(best[i]!.from - ranked[1][i]!.from) <= 10 }
    if ranked.count > 1 {
        let other = ranked[1]
        var next = [Double](repeating: 0, count: words.count), at = Double.infinity
        for i in words.indices.reversed() { next[i] = at; if let hit = best[i] { at = Double(hit.from) } }
        var done = -1
        for i in words.indices {
            if best[i] == nil, let hit = other[i], hit.from > done, Double(hit.from) < next[i] { best[i] = hit }
            if let hit = best[i] { done = hit.from }
        }
    }
    // verses the listener missed say nothing about whether these are the words of this song
    let wholePace = paceOf(best)
    var missed = [Bool](repeating: false, count: words.count), n = 0
    while n < words.count {
        let to = best[n...].firstIndex { $0 != nil } ?? words.count
        if to - n >= 12, missedThere(to - n, n > 0 ? best[n - 1]!.to : 0, to < words.count ? best[to]!.from : .max, ears, wholePace) { for k in n..<to { missed[k] = true } }
        n = to + 1
    }
    var first = 0, linesHit = 0, linesMissed = 0, silent: [Bool] = []
    for line in split {
        let hits = line.indices.filter { best[first + $0] != nil }.count
        if !line.isEmpty, Double(hits) / Double(line.count) >= 0.34 { linesHit += 1 } else if !line.isEmpty, missed[first..<first + line.count].allSatisfy({ $0 }) { linesMissed += 1 }
        silent.append(!line.isEmpty && Double(hits) / Double(line.count) < 0.25)
        first += line.count
    }
    let found = best.filter { $0 != nil }.count, asked = max(missed.filter { !$0 }.count, 1), sungLines = split.filter { !$0.isEmpty }.count - linesMissed
    if found < 12 && linesMissed > 0 || Double(found) / Double(asked) < 0.4 || Double(linesHit) / Double(sungLines) < 0.55 { return nil }
    // several words at one moment: the listener knew the words there, but not when they were sung
    let heaped = best.indices.map { i in i > 0 && i + 1 < best.count && best[i] != nil && best[i - 1] != nil && best[i + 1] != nil && best[i + 1]!.from - best[i - 1]!.from < 12 }
    for i in best.indices where heaped[i] || i > 0 && heaped[i - 1] || i + 1 < heaped.count && heaped[i + 1] { best[i] = nil }
    if !timed.isEmpty { fillFromTimed(&best, words, lineOf, silent, timed, sure) }
    dropChance(&best)
    // words nobody heard go at the pace of this song at most
    let paces = best.indices.dropLast().compactMap { i in lineOf[i] == lineOf[i + 1] ? best[i].flatMap { a in best[i + 1].map { $0.from - a.from } } : nil }.sorted()
    let pace = paces.count < 20 ? 30.0 : Double(min(max(paces[paces.count / 2], 15), 30))
    var starts = best.map { $0?.from }, ends = best.map { $0?.to }, i = 0
    while i < words.count {
        if starts[i] == nil {
            var to = i
            while to < words.count, starts[to] == nil { to += 1 }
            let from = i > 0 ? Double(min(ends[i - 1]!, (to < words.count ? starts[to] : nil) ?? .max)) : max(Double((to < words.count ? starts[to] : nil) ?? 0) - Double(to - i) * pace, 0)
            // a missed verse has its breaths too
            let usual = missed[i] && missed[to - 1] ? max(wholePace, pace) : pace
            let each = to < words.count ? min(max(Double(starts[to]!) - from, 0) / Double(to - i), usual) : usual
            // words that open the next heard word's line wait for it, or that line would start in the pause before it
            let pause = to < words.count ? max(Double(starts[to]!) - from - Double(to - i) * each, 0) : 0
            for k in i..<to {
                let at = from + (to < words.count && lineOf[k] == lineOf[to] ? pause : 0)
                starts[k] = jsRound(at + Double(k - i) * each); ends[k] = jsRound(at + Double(k - i + 1) * each)
            }
            i = to - 1
        }
        i += 1
    }
    first = 0
    return split.map { line in
        let at = starts[first..<first + line.count].map { $0! }
        first += line.count
        return line.isEmpty ? [] : at + [max(ends[first - 1]!, at.last!)]
    }
}

/** Puts exact word times on the rows. False (and nothing changed) when the times are for other lyrics. */
func useWordTimes(_ rows: inout [LyricRow], _ words: [[Int]]?, _ at: [Double]?) -> Bool {
    guard let words, words.count == rows.count else { return false }
    let fits = rows.indices.allSatisfy { i in
        (at == nil || abs(rows[i].t * 100 - at![i]) <= 1) && max(words[i].count - 1, 0) == (rows[i].main.isEmpty ? 0 : rows[i].texts.count)
    }
    if !fits { return false }
    var done = 0.0
    for i in rows.indices {
        let was = rows[i].t, times = words[i].map { Double($0) / 100 }
        if times.count < 2 {
            // an ad-lib on its own belongs to the line after it, so it doesn't light up through a long intro
            let next = words[(i + 1)...].first { $0.count > 1 }
            rows[i].t = at == nil ? max(done, next.map { Double($0[0]) / 100 - 2.5 } ?? 0) : max(rows[i].t, done)
            continue
        }
        let sung = Array(times.dropLast()), end = times.last!
        rows[i].words = sung
        rows[i].end = end
        rows[i].t = max(sung[0] - 0.05, i > 0 ? rows[i - 1].t + 0.05 : 0)
        for a in rows[i].adlibs.indices {
            let after = rows[i].adlibs[a].after
            rows[i].adlibs[a].t = after == nil ? rows[i].adlibs[a].t + rows[i].t - was : after! >= sung.count ? end : after! > 0 ? (sung[after! - 1] + sung[after!]) / 2 : rows[i].t
        }
        done = end
    }
    for i in rows.indices.dropLast().reversed() { rows[i].t = min(rows[i].t, rows[i + 1].t) }
    for i in rows.indices.dropLast() { for a in rows[i].adlibs.indices { rows[i].adlibs[a].t = max(min(rows[i].adlibs[a].t, rows[i + 1].t - 0.3), rows[i].t) } }
    return true
}

private let offsetLine = Pattern(#"^\s*\[offset:\s*([+-]?\d+)\s*]"#, ignoreCase: true)
private let stamp = Pattern(#"\[(\d+):(\d+(?:[.:]\d+)?)]"#)
private let anyStamp = Pattern(#"\[\d+:[\d.:]+]|<\d+:[\d.:]+>"#)

func parseLrc(_ text: String) -> [LyricLine] {
    var lines: [LyricLine] = [], shift = 0.0
    for raw in text.lines {
        if let offset = offsetLine.groups(raw) { shift = Double(offset[1].replacingOccurrences(of: "+", with: ""))! / 1000; continue }
        let line = SPACES.replace(anyStamp.replace(raw, " "), " ").trimmed
        for found in stamp.allGroups(raw) { lines.append(LyricLine(t: Double(found[1])! * 60 + Double(found[2].replacingOccurrences(of: ":", with: "."))!, text: line)) }
    }
    guard lines.contains(where: { !$0.text.isEmpty }) else { return [] }
    return lines.enumerated().sorted { ($0.element.t, $0.offset) < ($1.element.t, $1.offset) }.map { LyricLine(t: $0.element.t - shift, text: $0.element.text) }
}

public func lyricLineAt(_ rows: [LyricRow], _ time: Double) -> Int {
    var index = -1
    while index + 1 < rows.count, rows[index + 1].t <= time { index += 1 }
    return index
}

/** How much of a row's words have been sung, counted in letters: 0 at its start, all of them at its end. */
public func lyricLetters(_ row: LyricRow, _ time: Double) -> Double {
    guard let words = row.words else { return min(max((time - row.t) / (row.sung * 0.85), 0), 1) * Double(row.main.units) }
    var i = words.count - 1
    while i > 0, words[i] > time { i -= 1 }
    let last = i + 1 == words.count, long = Double(row.texts[i].units)
    let room = max((last ? row.end : words[i + 1]) - words[i], 0.04), takes = 0.1 + long * 0.06
    // runs on into the next word, and waits at the end of a word only when the voice really pauses
    let pauses = room > takes + 0.35
    let through = min(max((time - words[i]) / (pauses ? takes : room), 0), 1)
    return row.texts.prefix(i).reduce(0) { $0 + Double($1.units + 1) } + (pauses || last ? long : long + 1) * (pauses ? 1 - (1 - through) * (1 - through) : through)
}

/** The line is over and the next one is far off: it doesn't stay lit through a long instrumental. */
public func lyricRests(_ rows: [LyricRow], _ index: Int, _ time: Double) -> Bool {
    guard rows.indices.contains(index), rows[index].words != nil else { return false }
    return time > rows[index].end + 2 && (index + 1 >= rows.count || rows[index + 1].t > rows[index].end + 2.4)
}

public struct TimedLyrics { public var rows: [LyricRow]; public let fromVoice, exact: Bool }

/** Same order of trust as the site: heard word times first, then the timed file for this length. */
public func timeLyrics(_ lyrics: JSON, seconds: Double, times: JSON?) -> TimedLyrics {
    func number(_ value: Any?) -> Double? { (value as? NSNumber)?.doubleValue }
    let synced = (lyrics["synced"] as? [JSON] ?? []).compactMap { one in number(one["duration"]).flatMap { long in (one["lrc"] as? String).map { LrcVersion(duration: long, lrc: $0) } } }
    if let ears = earsIn(times) {
        var rows = lyricTextRows(lyrics.text("lyrics"))
        if !rows.isEmpty, let byEar = lyricTimesByEar(rows.map(\.main), ears, timed: timedWords(synced, seconds)), useWordTimes(&rows, byEar, nil) { return TimedLyrics(rows: rows, fromVoice: true, exact: true) }
    }
    let near = seconds <= 0 ? nil : synced.filter { abs($0.duration - seconds) <= 3 }.min { abs($0.duration - seconds) < abs($1.duration - seconds) }
    var rows = near.map { lyricRows(parseLrc($0.lrc)) } ?? []
    let words = (times?["words"] as? [[Any]])?.map { $0.compactMap { number($0).map { Int($0) } } }
    let exact = useWordTimes(&rows, words, (times?["at"] as? [Any])?.compactMap(number))
    return TimedLyrics(rows: rows, fromVoice: false, exact: exact)
}

// MARK: which version's words

public struct FittingLyrics { public let index: Int, text: String, score: Double }

/** Lyrics as this file sings them: a verse of another version (nobody sings it here, and there is no time for it either) is left out. Nil when they are not this song's words. */
private func fitLyrics(_ text: String, _ heard: [Heard], _ seconds: Double) -> (text: String, score: Double)? {
    var blocks: [(lines: [String], words: [String])] = [], fresh = true
    for line in text.lines.map(\.trimmed) {
        if line.isEmpty { fresh = true; continue }
        if fresh || sectionLine.matches(line) || blocks[blocks.count - 1].lines.count >= 4 { blocks.append(([], [])); fresh = false }
        blocks[blocks.count - 1].lines.append(line)
        blocks[blocks.count - 1].words += lyricTextRows(line).flatMap { $0.main.isEmpty ? [] : $0.texts }
    }
    let hits = findWords(blocks.flatMap(\.words), heard)
    let pace = paceOf(hits), songEnd = max(Int(seconds * 100), heard.last?.to ?? 0)
    var first = 0, found = 0, count = 0, kept: [String] = [], sung: [Int] = [], unsung: [Bool] = []
    var rooms = [Int](repeating: 0, count: blocks.count), missed = [Bool](repeating: false, count: blocks.count)
    for block in blocks {
        let from = first
        first += block.words.count
        let here = hits[from..<first].filter { $0 != nil }.count
        sung.append(here); unsung.append(false)
        if block.words.count >= 6, Double(here) / Double(block.words.count) < 0.2 {
            let before = hits[..<from].last { $0 != nil }??.to ?? 0, after = hits[first...].first { $0 != nil }??.from ?? .max
            rooms[unsung.count - 1] = min(after, songEnd) - before
            unsung[unsung.count - 1] = Double(heard.filter { $0.from >= before && $0.to <= after }.count) < Double(block.words.count) * 0.4
        }
    }
    // a line or two is more likely to have been misheard than to be missing
    var i = 0
    while i < blocks.count {
        let end = unsung[i...].firstIndex(of: false) ?? blocks.count
        func size(_ run: Range<Int>) -> Int { blocks[run].reduce(0) { $0 + $1.words.count } }
        if size(i..<end) < 30 { for n in i..<end { unsung[n] = false } } else {
            // before the first and after the last heard words, as much as there is time for
            var fits = i..<end
            while !fits.isEmpty, Double(size(fits)) * pace * 0.8 > Double(rooms[i]) { fits = i == 0 ? fits.lowerBound + 1..<end : end == blocks.count ? i..<fits.upperBound - 1 : i..<i }
            for n in fits { unsung[n] = false; missed[n] = true }
        }
        i = end + 1
    }
    for (n, block) in blocks.enumerated() where !unsung[n] {
        found += sung[n]; count += missed[n] ? 0 : block.words.count
        kept.append(block.lines.joined(separator: "\n"))
    }
    let covered = Double(found) / Double(max(heard.count, 1))
    let whole = kept.count < blocks.count && covered < 0.45 ? nil : (text: kept.joined(separator: "\n"), score: Double(found) / Double(max(count, 1)) * covered)
    guard Double(heard.count) < Double(first) * 0.6, let part = fitPart(blocks.flatMap(\.lines), heard, seconds) else { return whole }
    return whole.map { $0.score >= part.score } == true ? whole : part
}

/** A snippet or a partial leak: the stretch of the lyrics that is sung in it. */
private func fitPart(_ lines: [String], _ heard: [Heard], _ seconds: Double) -> (text: String, score: Double)? {
    var words: [String] = [], lineOf: [Int] = []
    for (i, line) in lines.enumerated() { for row in lyricTextRows(line) where !row.main.isEmpty { for word in row.texts { words.append(word); lineOf.append(i) } } }
    let hits = findWords(words, heard, part: true), found = hits.filter { $0 != nil }.count
    guard found >= 12, let a = hits.firstIndex(where: { $0 != nil }), let b = hits.lastIndex(where: { $0 != nil }) else { return nil }
    var from = lineOf[a], to = lineOf[b]
    let covered = Double(found) / Double(heard.count), sung = Double(found) / Double(lineOf.filter { $0 >= from && $0 <= to }.count)
    // lines that had the time to be sung before or after it may just not have been heard: they stay
    let pace = paceOf(hits) * 0.8, end = max(seconds * 100, Double(heard[heard.count - 1].to))
    while from > 0, Double(a - lineOf.firstIndex { $0 >= from - 1 }!) * pace <= Double(hits[a]!.from) { from -= 1 }
    while to < lines.count - 1, Double(lineOf.lastIndex { $0 <= to + 1 }! - b) * pace <= end - Double(hits[b]!.to) { to += 1 }
    return covered < 0.45 || sung < 0.45 ? nil : (lines[from...to].joined(separator: "\n"), sung * covered)
}

func earsIn(_ times: JSON?) -> [[Heard]]? {
    (times?["ears"] as? [[[Any]]])?.map { $0.compactMap { word -> Heard? in
        guard word.count > 2, let from = (word[1] as? NSNumber)?.doubleValue, let to = (word[2] as? NSNumber)?.doubleValue else { return nil }
        return Heard(word: word[0] as? String ?? "", from: Int(from), to: Int(to))
    } }
}

/** Lyrics laid over what was heard. `at` is the place among the heard words for each word of the lyrics, or -1. */
private struct Laid {
    let lines: [String]
    var words: [String] = [], lineOf: [Int] = [], at: [Int] = [], count = 0
    init(_ lines: [String], _ heard: [Heard]) {
        self.lines = lines
        for (i, line) in lines.enumerated() { for row in lyricTextRows(line) where !row.main.isEmpty { for word in row.texts { words.append(word); lineOf.append(i) } } }
        at = places(words, heard, part: false)
        count = at.filter { $0 >= 0 }.count
    }
}

private func places(_ words: [String], _ heard: [Heard], part: Bool) -> [Int] {
    var next = 0
    return findWords(words, heard, part: part).map { hit in
        guard let hit else { return -1 }
        while heard[next].from != hit.from || heard[next].to != hit.to || heard[next].word != hit.word { next += 1 }
        next += 1
        return next - 1
    }
}

/** The lines that are sung in this piece and how many words they have, or nil. */
private func sungIn(_ known: Laid, _ piece: [Heard]) -> (lines: [String], size: Int)? {
    var all: [(line: Int, size: Int, at: [Int])] = []
    for (line, at) in zip(known.lineOf, places(known.words, piece, part: true)) {
        if all.last?.line != line { all.append((line, 0, [])) }
        all[all.count - 1].size += 1
        if at >= 0 { all[all.count - 1].at.append(at) }
    }
    func share(_ i: Int) -> Double { Double(all[i].at.count) / Double(all[i].size) }
    guard var first = all.indices.first(where: { share($0) >= 0.5 }), var last = all.indices.last(where: { share($0) >= 0.5 }) else { return nil }
    // the line before or after can be half misheard: it belongs when its words are there to be sung
    func fits(_ i: Int, _ spare: Int) -> Bool { all.indices.contains(i) && share(i) >= 0.3 && Double(spare) >= Double(all[i].size) * 0.6 }
    if fits(first - 1, all[first].at[0]) { first -= 1 }
    if fits(last + 1, piece.count - 1 - all[last].at[all[last].at.count - 1]) { last += 1 }
    let hits = all[first...last].flatMap(\.at), size = all[first...last].reduce(0) { $0 + $1.size }
    guard hits.count >= 12, Double(hits.count) / Double(size) >= 0.5, Double(hits.count) / Double(hits[hits.count - 1] - hits[0] + 1) >= 0.5 else { return nil }
    return (Array(known.lines[all[first].line...all[last].line]), size)
}

private func withOneRepeat(_ now: Laid, _ known: Laid, _ heard: [Heard]) -> Laid? {
    let marks = [(-1, -1)] + now.at.enumerated().filter { $0.element >= 0 }.map { ($0.offset, $0.element) } + [(now.words.count, heard.count)]
    for ((before, from), (after, to)) in zip(marks, marks.dropFirst()) {
        let free = to - from - 1
        // words that were only misheard have lyrics waiting in the same place
        if free < 12 || Double(after - before - 1) > Double(free) * 0.4 { continue }
        let place = before >= 0 ? now.lineOf[before] + 1 : after < now.words.count ? now.lineOf[after] : now.lines.count
        var start = from + 1
        for end in start + 1...to {
            // a long pause parts one stretch from the next
            if end < to, heard[end].from - heard[end - 1].to < 500 { continue }
            let sung = end - start >= 12 ? sungIn(known, Array(heard[start..<end])) : nil
            start = end
            guard let sung else { continue }
            let next = Laid(Array(now.lines[..<place]) + sung.lines + Array(now.lines[place...]), heard)
            if Double(next.count - now.count) >= max(10, Double(sung.size) * 0.4) { return next }
        }
    }
    return nil
}

/** Some files play a part of the song again, which the lyrics have only once. Every stretch that was heard but has no lines of its own gets a copy of the lines that are sung in it. */
private func addRepeats(_ text: String, _ heard: [Heard]) -> String {
    let known = Laid(text.lines, heard)
    var now = known
    // each round adds one stretch. No file repeats itself more often than this
    for _ in 0..<8 { guard let next = withOneRepeat(now, known, heard) else { break }; now = next }
    return now.lines.joined(separator: "\n")
}

/** Which of these lyrics are sung in the file the times were heard in, or nil when none are. */
public func chooseLyrics(_ texts: [String], _ times: JSON?, seconds: Double = 0) -> FittingLyrics? {
    guard let ears = earsIn(times), let heard = ears.first else { return nil }
    var best: FittingLyrics?
    for (i, text) in texts.enumerated() {
        guard let fit = fitLyrics(text, heard, seconds), fit.score > best?.score ?? -1, lyricTimesByEar(lyricTextRows(fit.text).map(\.main), ears) != nil else { continue }
        best = FittingLyrics(index: i, text: fit.text, score: fit.score)
    }
    return best.map { FittingLyrics(index: $0.index, text: addRepeats($0.text, heard), score: $0.score) }
}

/** What was heard, as lines: for a version nobody has written down. */
public func heardLyrics(_ times: JSON?) -> String {
    guard let heard = earsIn(times)?.first, heard.count >= 12 else { return "" }
    var lines: [String] = [], line: [String] = []
    for (i, word) in heard.enumerated() {
        line.append(word.word.filter { !"()[]".contains($0) })
        let pause = i + 1 < heard.count ? heard[i + 1].from - word.to : .max
        if pause < 60, !(line.count >= 7 && pause >= 20), line.count < 12 { continue }
        let text = line.filter { !$0.isEmpty }.joined(separator: " ")
        if !text.isEmpty { lines.append(text.prefix(1).uppercased() + text.dropFirst()) }
        line = []
    }
    return lines.joined(separator: "\n")
}

/** Whether a timed file for this length is known. */
public func hasTimedFile(_ lyrics: JSON, seconds: Double) -> Bool {
    // while the length is not known yet, any of them may be the one
    (lyrics["synced"] as? [JSON] ?? []).contains { seconds <= 0 || abs((($0["duration"] as? NSNumber)?.doubleValue ?? -100) - seconds) <= 3 }
}

private let geniusWords = Pattern(#"JSON\.parse\('([\s\S]*?)'\)\)"#)
private let escapedMark = Pattern(#"\\([\s\S])"#)
private let geniusBody = Pattern(#"rg_embed_body[^>]*>([\s\S]*?)<div class="rg_embed_footer"#)
private let lineBreak = Pattern(#"<br\s*/?>"#), paragraphEnd = Pattern("</p>"), anyTag = Pattern("<[^>]*>"), rawBreak = Pattern(#"[\r\n]+"#), numbered = Pattern("&#(x?)([0-9a-fA-F]+);")

/** The words in the script Genius gives out for showing a song elsewhere. Empty when it holds none. */
public func geniusLyrics(_ script: String) -> String {
    guard let packed = geniusWords.groups(script)?[1],
          let html = try? JSONSerialization.jsonObject(with: Data(escapedMark.replace(packed, "$1").utf8), options: .fragmentsAllowed) as? String,
          let body = geniusBody.groups(html)?[1] else { return "" }
    var text = anyTag.replace(paragraphEnd.replace(lineBreak.replace(rawBreak.replace(body, ""), "\n"), "\n\n"), "")
    for (name, mark) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&nbsp;", " ")] { text = text.replacingOccurrences(of: name, with: mark) }
    while let found = numbered.groups(text) { text = text.replacingOccurrences(of: found[0], with: Unicode.Scalar(UInt32(found[2], radix: found[1].isEmpty ? 10 : 16) ?? 32).map { String(Character($0)) } ?? "") }
    return text.replacingOccurrences(of: "&amp;", with: "&").lines.map(\.trimmed).joined(separator: "\n").trimmed
}
