import Foundation
import XCTest
@testable import Core

/** Every rule must give the answer the site itself gave (fixtures/make.js saves them). */
final class SameAsSiteTests: XCTestCase {
    func testScrobbleAt() { XCTAssertEqual([0, 30, 100, 600].map(scrobbleAt), [20, 20, 50, 240]) }
    static let text = try! String(contentsOfFile: ProcessInfo.processInfo.environment["SITE_ANSWERS"]!, encoding: .utf8)
    static let site = parseJSON(text) as! JSON
    static let lists = (site["lists"] as! [String: [JSON]]).mapValues { $0.map(Song.init) }
    var checks: [String: JSON] { Self.site["checks"] as! [String: JSON] }

    func testSongsAndEras() {
        let rules = ["usual": ShowRules(), "hidden": ShowRules(hideSnippets: true, hidePartial: true), "all": ShowRules(showUnavailable: true)]
        for (list, check) in checks { for (name, wanted) in check["settings"] as! [String: JSON] {
            let visible = rules[name]!.visible(Self.lists[list]!)
            XCTAssertEqual(wanted["visible"] as! [String], visible.map(\.key), "\(list) \(name)")
            XCTAssertEqual(wanted["playable"] as! Int, visible.filter(rules[name]!.playable).count)
            let eras = erasOf(visible)
            XCTAssertEqual((wanted["eras"] as! [JSON]).map { [$0.text("era"), $0.text("text"), $0.text("more"), "\($0["year"] as? Int ?? 0)"] }, eras.map { [$0.name, $0.countText, "\($0.more)", "\($0.year)"] })
        } }
    }
    func testSongsThatAreOutCanBeLeftOut() {
        let songs = [Song(["name": "Power trip [V1]", "isOut": true]), Song(["name": "Swerve"])], rules = ShowRules(hideReleased: true)
        XCTAssertEqual([1, 2], [rules.visible(songs).count, ShowRules().visible(songs).count])
        XCTAssertFalse(rules.playable(songs[0]))
    }
    func testSortingInsideAnEra() {
        let songs = [["b", "Snippet", "Lossless", "0:30"], ["★ C", "OG File", "CD Quality", "2:00"], ["a", "Full", "High Quality", "3:10"], ["Ä2", "OG File", "Lossless", ""], ["d", "Rumored", "", "9:00"], ["e", "OG File", "CD Quality", "2:00"]]
            .map { Song(["name": $0[0], "availableLength": $0[1], "quality": $0[2], "length": $0[3], "era": "x"]) }
        for (how, wanted) in [(EraSort.tracker, "b★aÄde"), (.leak, "Ä★eabd"), (.quality, "Äb★ead"), (.length, "a★ebÄd"), (.name, "aÄb★de")] {
            XCTAssertEqual(wanted, how.sorted(songs).map { String($0.name.first!) }.joined(), how.rawValue)
        }
        let queue = PlayQueue()
        queue.setSongs(songs, ShowRules())
        queue.sortEra(.leak)
        queue.playAll(["x"], shuffle: false)
        XCTAssertEqual("Ä2", queue.current?.name)
        queue.sortEra(.name)
        XCTAssertEqual("b", queue.items.first?.song.name)
    }
    func testTitles() {
        let rules = TitleRules()
        for (list, check) in checks { for (song, wanted) in zip(Self.lists[list]!, check["titles"] as! [[Any]]) {
            XCTAssertEqual(wanted.map { "\($0)" }, [songHeading(song, rules), songCredits(song, rules), stripEmoji(song.name), song.unavailable, "\(trackSeconds(song.length))"])
        } }
        var long = rules
        long.on["prod"] = true
        for (list, check) in checks { for (song, wanted) in zip(Self.lists[list]!, check["headings"] as! [[String]]) {
            let (title, producers) = splitHeading(song, long)
            XCTAssertEqual(wanted, [title, producers])
        } }
    }
    func testMomentsOfAnEdit() {
        let edit = SongEdit(#"{"parts":[{"a":10,"b":20,"in":0,"out":0},{"a":30,"b":40,"in":0,"out":2}],"length":50}"#)!
        XCTAssertEqual([10, 32, 40], [0, 12, 99].map(edit.toFile)); XCTAssertEqual([0, 10, 15, 20], [5, 25, 35, 50].map(edit.fromFile)); XCTAssertEqual(50, edit.length)
        // the end moved in front of the middle, with silence between them
        let moved = SongEdit(#"{"parts":[{"a":30,"b":40},{"a":10,"b":20,"gap":2}],"length":50}"#)!
        XCTAssertEqual([0, 5, 11, 13, 99].map(moved.toFile), [30, 35, 10, 11, 20]); XCTAssertEqual([35, 11, 5, 25, 45].map(moved.fromFile), [5, 13, 0, 0, 22])
        // a part on the other track that plays under the first one, and one after both
        let two = SongEdit(#"{"parts":[{"a":0,"b":10},{"a":20,"b":22,"gap":-5,"track":1},{"a":30,"b":35,"gap":3}],"length":50}"#)!
        XCTAssertEqual([8, 11].map(two.toFile), [8, 31]); XCTAssertEqual([21, 31].map(two.fromFile), [6, 11]); XCTAssertEqual([50 - 30, 22, 15], [edit.plays, moved.plays, two.plays])
        XCTAssertNil(SongEdit(#"{"parts":null,"length":50}"#)); XCTAssertNil(SongEdit("nonsense"))
    }
    func testEditsFollowAnAccount() {
        func edit(_ fade: Double) -> SongEdit { SongEdit("{\"parts\":[{\"a\":1,\"b\":9.123456789,\"in\":\(fade),\"track\":1}],\"length\":50}")! }
        let mine: [String: EditSync.Mine] = ["old": .init(link: "/stream/a", edit: edit(0), changed: nil), "sent": .init(link: "/stream/b", edit: edit(0), changed: 0), "new": .init(link: "/stream/c", edit: edit(0), changed: 90), "lost": .init(link: "", edit: edit(0), changed: nil)]
        let gone = ["gone": EditSync.Gone(link: "/stream/d", changed: 95)]
        func sent(_ first: Bool) -> [String: JSON] { Dictionary(uniqueKeysWithValues: EditSync.outgoing(mine, gone, first: first, now: 100).map { ($0.text("key"), $0) }) }
        XCTAssertEqual(Set(sent(false).keys), ["old", "new", "gone"]); XCTAssertEqual(Set(sent(true).keys), ["old", "sent", "new", "gone"])
        XCTAssertEqual(sent(false)["new"]?["age"] as? Double, 10000); XCTAssertTrue(sent(false)["old"]?["age"] is NSNull); XCTAssertTrue(sent(false)["gone"]?["parts"] is NSNull)
        // what goes out comes back the same
        let back = EditSync.answer(parseJSON(jsonText(["edits": EditSync.outgoing(mine, gone, first: true, now: 100)] as JSON)) as! JSON)!
        XCTAssertEqual(back.count, 4); XCTAssertTrue(back.first { $0.key == "new" }!.edit!.sounds(like: edit(0))); XCTAssertNil(back.first { $0.key == "gone" }!.edit)
        XCTAssertNil(EditSync.answer(["ok": true]))
        func theirs(_ edit: SongEdit?) -> EditSync.Theirs { .init(key: "k", link: "/stream/a", edit: edit) }
        XCTAssertTrue(EditSync.isNew(theirs(edit(0)), nil, nil)); XCTAssertFalse(EditSync.isNew(theirs(edit(0)), mine["sent"], nil))
        XCTAssertTrue(EditSync.isNew(theirs(edit(3)), mine["sent"], nil), "only a fade changed"); XCTAssertFalse(EditSync.isNew(theirs(edit(3)), mine["new"], nil))
        XCTAssertTrue(EditSync.isNew(theirs(nil), mine["sent"], nil)); XCTAssertFalse(EditSync.isNew(theirs(nil), nil, nil)); XCTAssertFalse(EditSync.isNew(theirs(edit(0)), nil, gone["gone"]))
    }
    func testSavedFilesAreNamedLikeTheTitle() {
        let song = Song(["name": "⭐ Luh geëky [V2]\n(feat. Yeat) (prod. Sserotonin & flansie)", "era": "x"])
        var rules = TitleRules()
        XCTAssertEqual(songHeading(song, rules), fileTags(song, rules).title); XCTAssertEqual("prod. Sserotonin & flansie", fileTags(song, rules).comment)
        XCTAssertFalse(fileTags(song, rules).title.contains("prod."))
        rules.on["prod"] = true; rules.on["feat"] = false; rules.hideEmoji = true
        XCTAssertEqual("Luh geëky [V2] (prod. Sserotonin & flansie)", fileTags(song, rules).title)
    }
    func testSearch() {
        for (list, check) in checks {
            let index = SearchIndex(ShowRules().visible(Self.lists[list]!))
            for (query, wanted) in check["search"] as! [String: [String]] { XCTAssertEqual(wanted, index.find(query).prefix(60).map(\.key), "\(list): \(query)") }
        }
    }
    func testCovers() {
        let written = Self.text[Self.text.range(of: "\"covers\":{\"yeat\":")!.lowerBound...]
        for (artist, saved) in Self.site["covers"] as! [String: JSON] {
            func links(_ name: String) -> Links {
                let mine = written[written.range(of: "\"\(artist)\":{")!.upperBound...]
                let part = mine[mine.range(of: "\"\(name)\":{")!.upperBound...]
                return Links(saved[name], writtenIn: String(part[..<part.firstIndex(of: "}")!]))
            }
            let covers = Covers(found: links("found"), hand: links("hand")), moving = links("moving")
            for (era, wanted) in zip(erasOf(ShowRules().visible(Self.lists[artist]!)), saved["answers"] as! [[String]]) {
                XCTAssertEqual(wanted, [era.name, covers.of(era.name, era.songs[0]), movingCover(moving, era.name)])
            }
        }
    }
    func testLyrics() {
        for saved in Self.site["lyrics"] as! [JSON] {
            let name = saved.text("name"), timed = timeLyrics(saved["lyrics"] as! JSON, seconds: (saved["seconds"] as! NSNumber).doubleValue, times: saved["times"] as? JSON)
            let wanted = saved["answer"] as! JSON, rows = wanted["rows"] as! [JSON]
            XCTAssertEqual([wanted["fromVoice"] as! Bool, wanted["exact"] as! Bool], [timed.fromVoice, timed.exact], name)
            XCTAssertEqual(rows.count, timed.rows.count, name)
            for (i, (row, mine)) in zip(rows, timed.rows).enumerated() {
                XCTAssertEqual(row.text("main"), mine.main, name)
                XCTAssertEqual((row["t"] as! NSNumber).doubleValue, mine.t, accuracy: 0.001, "\(name) row \(i)")
                XCTAssertEqual((row["words"] as? [NSNumber])?.map(\.doubleValue), mine.words, name)
                let adlibs = row["adlibs"] as! [JSON]
                XCTAssertEqual(adlibs.map { $0.text("text") }, mine.adlibs.map(\.text), name)
                for (a, b) in zip(adlibs, mine.adlibs) { XCTAssertEqual((a["t"] as! NSNumber).doubleValue, b.t, accuracy: 0.001, "\(name) row \(i)") }
            }
        }
    }
    /** fixtures/versions.js: IDGAF alone, with Ken Carson and with Drake, a snippet of it, both HO TELs, and songs with a verse the listener missed. */
    func testEveryVersionGetsItsOwnWords() throws {
        let saved = parseJSON(try String(contentsOfFile: ProcessInfo.processInfo.environment["VERSIONS"]!, encoding: .utf8)) as! JSON
        let lyrics = saved["lyrics"] as! [String: String], names = ["geniusKen", "geniusHotel2", "drake", "hotel1", "die", "typez", "turnty", "rich", "narcoticz"], ears = saved["ears"] as! JSON
        for (name, answer) in saved["answers"] as! [String: JSON] {
            let times: JSON = ["ears": ears[name]!], best = chooseLyrics(names.map { lyrics[$0]! }, times, seconds: ((saved["seconds"] as! JSON)[name] as? NSNumber)?.doubleValue ?? 0)
            XCTAssertEqual(answer.text("best"), best.map { names[$0.index] } ?? "", name)
            XCTAssertEqual(answer.text("text"), best?.text ?? "", name)
            XCTAssertEqual((answer["score"] as! NSNumber).doubleValue, best?.score ?? 0, accuracy: 0.0001, name)
            XCTAssertEqual(answer.text("heard"), heardLyrics(times), name)
            XCTAssertTrue(timeLyrics(["lyrics": best?.text ?? heardLyrics(times)], seconds: 0, times: times).fromVoice, name)
            XCTAssertEqual(answer["times"] as! [[Int]], lyricTimesByEar(lyricTextRows(best?.text ?? "").map(\.main), earsIn(times)!)!, name)
        }
        let genius = saved["genius"] as! JSON
        XCTAssertEqual(genius["lines"] as! [String], geniusLyrics(genius.text("script")).components(separatedBy: "\n").filter { !$0.isEmpty })
        XCTAssertEqual("", geniusLyrics("<!DOCTYPE html>"))
        XCTAssertNil(chooseLyrics([""], ["ears": ears["open"]!]))
    }
    func testShufflingReleasedLeavesThrowawaysOut() {
        func songs(_ kinds: [String]) -> [Song] { kinds.enumerated().map { Song(["name": "s\($0)", "section": "Released", "era": "x", "type": $1, "link": "/stream/\($0)"]) } }
        let queue = PlayQueue()
        queue.setSongs(songs(["Album Track", "Hosted Throwaway", "Feature", "SoundCloud Throwaway"]), ShowRules())
        queue.playAll([], shuffle: true)
        XCTAssertEqual(["s0", "s2"], ([queue.current!] + queue.items.map(\.song)).map(\.name).sorted())
        queue.playAll([], shuffle: false)
        XCTAssertEqual(4, queue.items.count + 1)
        queue.setSongs(songs(["Hosted Throwaway", "Other"]), ShowRules())
        queue.playAll([], shuffle: true)
        XCTAssertEqual(2, queue.items.count + 1)
    }
    func testLargeCovers() {
        XCTAssertEqual(["/sheet-image?artist=ken&era=X&v=2&large=1", "https://a/1200x1200bb.jpg", "https://a/b.png", ""], ["/sheet-image?artist=ken&era=X&v=2", "https://a/600x600bb.jpg", "https://a/b.png", ""].map(largeCover))
    }
    func testQueue() {
        let playable = ShowRules().visible(Self.lists["ken"]!).filter { $0.unavailable.isEmpty }, unique = Set(playable.map(\.key)).count
        let queue = PlayQueue()
        var heard: [Song] = []
        queue.play = { heard.append($0) }
        queue.setSongs(Self.lists["ken"]!, ShowRules())
        XCTAssertEqual(10, queue.items.count)
        let third = queue.items[2], order = queue.items.map(\.id)
        queue.remove(2)
        XCTAssertFalse(queue.items.contains { $0.id == third.id })
        queue.restore(third, at: 2)
        XCTAssertEqual(order, queue.items.prefix(10).map(\.id))
        let era = playable[0].era, inEra = playable.filter { $0.era == era }
        queue.playAll([era], shuffle: false)
        for _ in inEra { queue.next() }
        XCTAssertEqual(inEra + [inEra[0]], heard)
        // several picked eras: every song of theirs, and none of another
        let names = Set(playable.map(\.era)).sorted().prefix(3), both = Set(playable.filter { names.contains($0.era) }.map(\.key))
        heard = []
        queue.playAll(Array(names), shuffle: true)
        XCTAssertEqual("3 eras", queue.era)
        for _ in 1..<both.count { queue.next() }
        XCTAssertEqual(both, Set(heard.map(\.key)))
        heard = []
        queue.playAll([], shuffle: true)
        for _ in 1..<unique { queue.next() }
        XCTAssertEqual(unique, Set(heard.map(\.key)).count)
        queue.playAll([era], shuffle: false)
        queue.add(playable[5])
        queue.playAll([], shuffle: false)
        XCTAssertEqual(playable[5], queue.items[0].song)
        queue.clearManual()
        heard = []
        let list = Array(playable[20..<23])
        queue.playPlaylist("a", "A", list, from: list[1], shuffled: false)
        queue.next(); queue.next()
        XCTAssertEqual([list[1], list[2], list[0]], heard)
        XCTAssertTrue(queue.previous())
        XCTAssertEqual(list[2], heard.last)
        queue.next()
        XCTAssertTrue(queue.playlist == nil && !queue.items.isEmpty)
    }
    func testDeletedStaysDeletedAndChangesOnBothSidesAreKept() {
        func one(_ id: String, _ songs: Int = 0) -> JSON { ["id": id, "name": id, "songs": (0..<songs).map { ["name": "\($0)"] }] }
        func all(_ lists: JSON...) -> String { jsonText(lists) }
        let before = all(one("a"), one("b"), one("c"), one("d"), one("e"))
        // here: b deleted, c changed, d deleted, n new. elsewhere: a changed, d changed, e deleted, z new
        let here = all(one("a"), one("c", 1), one("e"), one("n")), there = all(one("a", 2), one("b"), one("c"), one("d", 3), one("z"))
        let both = parseJSON(Saved.bothChanges(device: here, account: there, agreed: before)) as! [JSON]
        XCTAssertEqual(["a2", "c1", "n0", "d3", "z0"], both.map { $0.text("id") + String(($0["songs"] as! [Any]).count) })
        let gone = Saved.combine(account: ["trackerPlaylists": all(one("a"))], device: ["trackerPlaylists": "[]"], unsent: ["trackerPlaylists"], first: false, agreed: ["trackerPlaylists": all(one("a"))])
        XCTAssertEqual("[]", gone["trackerPlaylists"])
    }
    func testAccountNeverLosesAnything() {
        let account = ["trackerPlaylists": #"[{"id":"a","name":"Mine","songs":[{"name":"x","added":"by a newer site"}]}]"#, "trackerPlaylists:ken": "[]", "trackerHideEmoji": "1"]
        var device = account; device["trackerHideEmoji"] = "0"
        XCTAssertEqual(device, Saved.combine(account: account, device: device, unsent: ["trackerHideEmoji"], first: false))
        XCTAssertEqual(account, Saved.combine(account: account, device: device, unsent: [], first: false))
        let phone = ["trackerPlaylists": #"[{"id":"b","name":"Phone","songs":[]},{"id":"c","name":"mine","songs":[]}]"#, "trackerHideEmoji": "0", "trackerMixArtists": "[]"]
        let both = Saved.combine(account: account, device: phone, unsent: Set(phone.keys), first: true)
        let lists = parseJSON(both["trackerPlaylists"]) as! [JSON]
        XCTAssertEqual(["Mine", "Phone"], lists.map { $0.text("name") })
        XCTAssertEqual("by a newer site", (lists[0]["songs"] as! [JSON])[0].text("added"))
        XCTAssertEqual(["1", "[]", "[]"], [both["trackerHideEmoji"], both["trackerMixArtists"], both["trackerPlaylists:ken"]])
    }
}
