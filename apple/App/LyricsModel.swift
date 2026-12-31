import Core
import Foundation
import Observation

/** Finds the words of the playing song and when each is sung. */
@MainActor @Observable final class LyricsModel {
    private(set) var timed: TimedLyrics?
    /** Changes with every song, so the page starts over. */
    private(set) var turn = 0
    /** Changes with every new set of rows. The page stays where it is: the same song only got better times. */
    private(set) var version = 0
    /** Where the words come from, when that needs saying. */
    private(set) var credit = ""
    private(set) var plain = ""
    private(set) var title = ""
    /** A line for the listener: what is being looked up, what is missing, why nothing follows. */
    private(set) var note = ""
    private(set) var link: String?
    private(set) var canRetry = false
    private(set) var shift = 0.0

    @ObservationIgnored private unowned let app: AppModel
    @ObservationIgnored private var open = false
    @ObservationIgnored private var shownFor: String?
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var data: JSON?
    @ObservationIgnored private var times: JSON?
    @ObservationIgnored private var fileSeconds = 0.0
    init(_ app: AppModel) { self.app = app }

    /** For a downloaded song: everything the page needs, to show it without a connection. Nil when it should be asked for again. */
    func fetch(_ song: Song) async -> JSON? {
        silent = song
        shownFor = nil
        load(song)
        await job?.value
        return data != nil ? pack : canRetry || app.offline ? nil : ["none": true]
    }
    @ObservationIgnored private var silent: Song?
    private var pack: JSON { var all: JSON = ["seconds": fileSeconds]; all["data"] = data; all["times"] = times; return all }
    private func take(_ kept: JSON, _ song: Song) async {
        data = kept["data"] as? JSON; times = kept["times"] as? JSON; fileSeconds = (kept["seconds"] as? NSNumber)?.doubleValue ?? 0
        await show(song)
    }

    func setOpen(_ on: Bool) { open = on; if on, let song = app.current { load(song) } }
    func songChanged(_ song: Song) {
        job?.cancel()
        shownFor = nil
        timed = nil; plain = ""; title = ""; link = nil; note = ""; credit = ""
        if open { load(song) }
    }
    func retry() { shownFor = nil; if let song = app.current { load(song) } }

    private func load(_ song: Song) {
        if shownFor == song.key { return }
        shownFor = song.key
        job?.cancel()
        turn += 1
        timed = nil; plain = ""; link = nil; credit = ""; canRetry = false; data = nil; times = nil; fileSeconds = 0
        title = songHeading(song, app.titles)
        note = "Looking up the lyrics…"
        let site = app.site, artist = app.artistOf(song)
        let kept = silent == nil ? app.downloads.lyrics(song).flatMap { $0["data"] == nil ? nil : $0 } : nil
        job = Task {
            if let kept, kept["times"] != nil || app.offline { return await take(kept, song) }
            let file = song.link.wholeMatch(of: #/\/(stream|imgur|pixeldrain|exoshare)\/([\w-]+)/#.ignoresCase())
            let kind = file.map { $0.1.lowercased() } ?? "", id = file.map { String($0.2) }
            async let words = site.send("/lyrics?title=\(encode(song.name))&artist=\(encode(artist))&versions=1")
            async let long = kind == "stream" ? site.send("/song-length/\(id!)") : nil
            async let saved = id == nil ? nil : site.send("/lyric-times/\(kind == "stream" ? "" : kind + "-")\(id!).json")
            let (reply, length, known) = await (words, long, saved)
            if Task.isCancelled { return }
            var found = reply.json
            guard reply.ok else { if let kept { return await take(kept, song) }; note = reply.error; canRetry = true; shownFor = nil; return }
            guard found["found"] as? Bool == true else {
                note = found.text("reason").isEmpty ? "No lyrics found." : found.text("reason")
                let query = found.text("query").isEmpty ? song.name : found.text("query")
                link = found.text("url").isEmpty ? "https://genius.com/search?q=\(encode("\(artist) \(query)"))" : found.text("url")
                return
            }
            if !found.text("embedId").isEmpty {
                found["lyrics"] = await genius(found.text("embedId"))
                if Task.isCancelled { return }
            }
            data = found
            times = known.flatMap { $0.ok && $0.text.hasPrefix("{") ? $0.json : nil }
            fileSeconds = (length?.json["seconds"] as? NSNumber)?.doubleValue ?? 0
            await settle()
            await show(song)
            if times == nil, let id { await listen(song, kind, id) }
            if silent == nil, !Task.isCancelled, app.downloads.has(song) { app.downloads.keep(pack, for: song) }
        }
    }

    /** The words on a Genius page, from the script Genius has for showing them elsewhere. */
    private func genius(_ page: String) async -> String {
        guard page.allSatisfy(\.isNumber) else { return "" }
        let reply = await app.site.send("https://genius.com/songs/\(page)/embed.js")
        return reply.ok ? geniusLyrics(reply.text) : ""
    }

    private var length: Double { fileSeconds > 0 ? fileSeconds : silent.map { Double(trackSeconds($0.length)) } ?? app.fileSeconds }

    /** A song can have several versions with other words: keeps the lyrics that are sung in this one. */
    private func settle() async {
        guard times?["ears"] != nil, var found = data else { return }
        var all: [JSON] = [found] + (found["others"] as? [String] ?? []).map { ["lyrics": $0, "source": "lrclib", "embedId": "", "url": ""] }
        func choose() async -> FittingLyrics? {
            let texts = all.map { $0.text("lyrics") }, seconds = length
            nonisolated(unsafe) let heard = times
            return await Task.detached { chooseLyrics(texts, heard, seconds: seconds) }.value
        }
        var best = await choose()
        for page in found["embeds"] as? [JSON] ?? [] where (best?.score ?? 0) < 0.4 && page.text("embedId") != found.text("embedId") {
            let words = await genius(page.text("embedId"))
            if Task.isCancelled { return }
            if words.isEmpty { continue }
            all.append(page.merging(["lyrics": words]) { $1 })
            best = await choose()
        }
        if Task.isCancelled { return }
        if let best { found.merge(all[best.index]) { $1 }; found["lyrics"] = best.text }
        else if !hasTimedFile(found, seconds: length) {
            let heard = heardLyrics(times)
            if !heard.isEmpty { found.merge(["lyrics": heard, "source": "heard", "embedId": "", "url": ""]) { $1 } }
        }
        data = found
    }

    /** The first time anyone opens a song's lyrics the site listens to the song, which takes a few seconds. */
    private func listen(_ song: Song, _ kind: String, _ id: String) async {
        let until = Date().addingTimeInterval(180)
        while Date() < until, !Task.isCancelled {
            let reply = await app.site.send("/lyric-ears/\(kind)/\(id)")
            let state = reply.ok ? reply.json.text("state") : (1...499).contains(reply.status) ? "none" : "listening"
            if Task.isCancelled { return }
            if state == "ready" { times = reply.json; await settle(); return await show(song) }
            if state != "listening" { break }
            if timed == nil, reply.ok { note = "Listening to the song to time these lyrics. They start following in a moment." }
            try? await Task.sleep(for: .milliseconds(1500))
        }
        if timed == nil, !Task.isCancelled { await show(song) }
    }

    private func show(_ song: Song) async {
        guard let found = data else { return }
        let length = length
        nonisolated(unsafe) let words = found, heard = times
        let result = await Task.detached { timeLyrics(words, seconds: length, times: heard) }.value
        if Task.isCancelled { return }
        plain = found.text("lyrics")
        timed = result.rows.isEmpty ? nil : result
        version += 1
        let source = found.text("source")
        link = source == "genius" ? (found.text("url").isEmpty ? "https://genius.com" : found.text("url")) : nil
        credit = source == "genius" ? "Words from Genius" : source == "heard" ? "Written down by ear, so some words can be wrong" : ""
        canRetry = plain.isEmpty
        shift = app.store[shiftKey(song)].flatMap(Double.init) ?? 0
        let others = (found["synced"] as? [JSON] ?? []).compactMap { ($0["duration"] as? NSNumber).map { clock($0.doubleValue) } }.joined(separator: ", ")
        note = timed != nil ? ""
            : plain.isEmpty ? "The words didn't load from Genius."
            : times?["ears"] != nil ? "These lyrics don't match what is sung in this version, so they can't follow it."
            : others.isEmpty ? "These lyrics aren't timed yet, so they can't follow the song."
            : "Not synced: this file is \(clock(length)), and the timed lyrics are for \(others)."
    }

    private func shiftKey(_ song: Song) -> String { "lyricsShift\(timed?.exact == true ? "Exact" : ""):\(song.key)" }
    func nudge(_ by: Double) {
        guard let song = app.current else { return }
        shift = ((shift + by) * 10).rounded() / 10
        app.store[shiftKey(song)] = shift == 0 ? nil : String(shift)
    }
    /** The song's time as the lyrics see it. */
    var time: Double { app.filePosition + (timed?.exact == true ? 0.04 : 0.12) + shift }
    func skip(to row: LyricRow) { app.seekInFile(row.t - shift) }
}
