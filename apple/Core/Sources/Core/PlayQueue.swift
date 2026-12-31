import Foundation

private let notOut = Pattern("throwaway|production|other", ignoreCase: true)

/** What plays next, with the site's rules. Knows nothing about sound: `play` is told what to start. */
public final class PlayQueue {
    public enum Origin { case manual, playlist, auto }
    public struct Item: Identifiable { public let song: Song, origin: Origin; public var id: String { song.key } }
    static let size = 10

    public var play: (Song) -> Void = { _ in }
    /** Newest first; the player keeps the list, previous falls back on it. */
    public var history: () -> [Song] = { [] }
    public private(set) var items: [Item] = []
    public private(set) var current: Song?
    public private(set) var shuffle = true
    /** The eras the music stays in; empty means all of them. */
    public private(set) var eras: [String] = []
    public var era: String? { eras.count > 1 ? "\(eras.count) eras" : eras.first }
    public private(set) var playlist: (id: String, name: String)?
    public private(set) var mix: [Song] = []
    /** Without a connection only what is on this device. */
    public var here: (Song) -> Bool = { _ in true }
    private func can(_ song: Song) -> Bool { rules.playable(song) && here(song) }
    private var rules = ShowRules(), visible: [Song] = [], played: Set<String> = [], dismissed: Set<String> = [], back: [Song] = []

    public init() {}

    /** Everything playable in the place the music comes from. */
    private func pool() -> [Song] {
        let all = everything()
        guard shuffle, all.allSatisfy({ $0.section == "Released" }) else { return all }
        // the Released tab also lists throwaways and the like, which never came out: only played when there is nothing else
        let out = all.filter { !notOut.matches($0.type) }
        return out.isEmpty ? all : out
    }
    private func everything() -> [Song] {
        if !mix.isEmpty { return mix.filter(can) }
        let playable = visible.filter(can)
        if eras.isEmpty { return playable }
        let inEra = playable.filter { eras.contains($0.era) }
        if inEra.isEmpty { return playable }
        return eras.count == 1 ? eraSort.sorted(inEra) : inEra
    }
    private func only(_ keep: Origin...) { items = items.filter { keep.contains($0.origin) } }
    private func place(_ songs: [Song]) -> [String: Int] { Dictionary(songs.enumerated().map { ($1.key, $0) }) { $1 } }
    private func around(_ value: Int, _ size: Int) -> Int { (value % size + size) % size }

    /** Another tracker, section or setting: what was added by hand (or by a playlist) stays. */
    public func setSongs(_ list: [Song], _ rules: ShowRules) {
        self.rules = rules
        visible = rules.visible(list)
        if mix.isEmpty { only(.manual, .playlist) }
        dismissed = []
        fill()
    }
    public func leaveEra() { eras = [] }
    /** The connection went or came back. */
    public func hereChanged() { items.removeAll { $0.origin == .auto && !here($0.song) }; fill() }

    public private(set) var eraSort = EraSort.tracker
    /** An era playing in order goes on in the new order. */
    public func sortEra(_ how: EraSort) {
        eraSort = how
        if eras.count == 1, !shuffle, playlist == nil { only(.manual); fill() }
    }

    private func fill() {
        guard playlist == nil, items.count < Self.size else { return }
        let pool = pool()
        var taken = Set(items.map(\.song.key))
        if let current { taken.insert(current.key) }
        var open = pool.filter { !taken.contains($0.key) && !dismissed.contains($0.key) && (!shuffle || !played.contains($0.key)) }
        if shuffle {
            while items.count < Self.size, !open.isEmpty {
                let song = open.remove(at: Int.random(in: open.indices))
                if taken.insert(song.key).inserted { items.append(Item(song: song, origin: .auto)) }
            }
        } else {
            let order = place(pool), from = current.flatMap { order[$0.key] } ?? -1
            open = open.filter { taken.insert($0.key).inserted }.sorted { around(order[$0.key]! - from - 1, pool.count) < around(order[$1.key]! - from - 1, pool.count) }
            items += open.prefix(Self.size - items.count).map { Item(song: $0, origin: .auto) }
        }
    }

    private func start(_ song: Song, remember: Bool = true) {
        if remember, let current { back.append(current); if back.count > 200 { back.removeFirst() } }
        current = song
        played.insert(song.key)
        items.removeAll { $0.origin == .auto && $0.song == song }
        fill()
        play(song)
    }

    public func playSong(_ song: Song) { if rules.playable(song) { start(song) } }

    /** The song that follows, already chosen, so it can be loaded before it is needed. */
    public var upNext: Song? { items.first { can($0.song) }?.song }
    @discardableResult public func next() -> Bool {
        items.removeAll { !rules.playable($0.song) }
        if let at = items.firstIndex(where: { here($0.song) }) { start(items.remove(at: at).song); return true }
        if !items.contains(where: { $0.origin == .playlist }) { exitPlaylist() }
        let pool = pool()
        if pool.isEmpty { return false }
        if !shuffle { start(pool[((pool.firstIndex { $0 == current } ?? -1) + 1) % pool.count]); return true }
        var open = pool.filter { !played.contains($0.key) }
        if open.isEmpty { // every song was heard: start over
            played = Set(current.map { [$0.key] } ?? [])
            open = pool.filter { !played.contains($0.key) }
        }
        start((open.isEmpty ? pool : open).randomElement()!)
        return true
    }
    public func previous() -> Bool {
        guard let song = back.popLast() ?? history().first(where: { $0 != current }) else { return false }
        start(song, remember: false)
        return true
    }
    /** A song that would not load is not worth going back to. */
    public func forgetLast() { _ = back.popLast() }

    private func exitPlaylist() {
        if playlist == nil { return }
        only(.manual, .auto)
        playlist = nil
    }
    private func fresh(_ newEras: [String] = []) {
        mix = []
        exitPlaylist()
        only(.manual)
        dismissed = []
        played = []
        eras = newEras
    }

    public func playAll(_ eras: [String], shuffle: Bool) {
        fresh(eras)
        self.shuffle = shuffle
        let pool = pool()
        if let song = shuffle ? pool.randomElement() : pool.first { start(song) }
    }
    public func playFromEra(_ era: String, _ song: Song) { if can(song) { fresh([era]); start(song) } }

    public func startMix(_ pool: [Song]) {
        let playable = pool.filter(can)
        guard let song = playable.randomElement() else { return }
        fresh()
        mix = playable
        shuffle = true
        start(song)
    }
    public func stopMix() {
        mix = []
        only(.manual, .playlist)
        played = []
        fill()
    }

    public func playPlaylist(_ id: String, _ name: String, _ songs: [Song], from: Song?, shuffled: Bool? = nil) {
        let playable = songs.filter(can)
        if playable.isEmpty { return }
        fresh()
        if let shuffled { shuffle = shuffled }
        var order = playable
        if let from {
            let at = playable.firstIndex(of: from) ?? 0
            let rest = Array(playable[(at + 1)...] + playable[..<at])
            order = [playable[at]] + (shuffle ? rest.shuffled() : rest)
        } else if shuffle { order.shuffle() }
        playlist = (id, name)
        items += order.dropFirst().map { Item(song: $0, origin: .playlist) }
        start(order[0])
    }

    /** `order` is the open playlist's own order, needed to put its songs back in line. */
    public func setShuffle(_ on: Bool, order: [Song]) {
        shuffle = on
        guard playlist != nil else { only(.manual, .playlist); return fill() }
        let rest = items.filter { $0.origin == .playlist }, spot = place(order.filter(can)), at = current.flatMap { spot[$0.key] } ?? 0
        only(.manual, .auto)
        func turn(_ item: Item) -> Int { spot[item.song.key].map { around($0 - at, max(spot.count, 1)) } ?? .max }
        items += on ? rest.shuffled() : rest.sorted { turn($0) < turn($1) }
    }

    public func add(_ song: Song, next: Bool = false) {
        if !rules.playable(song) { return }
        items.removeAll { $0.song == song }
        dismissed.remove(song.key)
        items.insert(Item(song: song, origin: .manual), at: next ? 0 : items.firstIndex { $0.origin != .manual } ?? items.count)
        fill()
    }
    public func playAt(_ index: Int) {
        guard items.indices.contains(index) else { return }
        let song = items[index].song
        items.removeFirst(index + 1)
        start(song)
    }
    public func remove(_ index: Int) {
        guard items.indices.contains(index) else { return }
        dismissed.insert(items.remove(at: index).song.key)
        fill()
    }
    /** Undoes `remove`. */
    public func restore(_ item: Item, at index: Int) {
        dismissed.remove(item.song.key)
        items.removeAll { $0.song == item.song }
        items.insert(item, at: min(index, items.count))
    }
    /** Moving a row makes it one the listener picked. */
    public func move(_ from: Int, _ to: Int) {
        guard items.indices.contains(from), items.indices.contains(to), from != to else { return }
        items.insert(Item(song: items.remove(at: from).song, origin: .manual), at: to)
    }
    public func clearManual() { only(.playlist, .auto); fill() }
}
