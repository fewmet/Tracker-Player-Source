import Master
import XCTest
@testable import Core

final class SoundTests: XCTestCase {
    func testSettingsSurviveAndStayInBounds() {
        var one = SoundSettings()
        XCTAssertFalse(one.master); XCTAssertFalse(one.eq)
        one.pull(3, 40); one.style = 5; one.level = 0.8; one.own = [.init(name: "Car", bars: one.bars)]
        XCTAssertEqual(one.bars[3], 12); XCTAssertEqual(SoundSettings(one.text), one)
        XCTAssertEqual(SoundSettings("nonsense"), SoundSettings()); XCTAssertEqual(SoundSettings(nil), SoundSettings())
        XCTAssertEqual(SoundSettings(#"{"style":8,"level":7,"bars":[1,2]}"#).style, 0, "no example to follow")
        XCTAssertEqual(SoundSettings(#"{"level":7}"#).level, 1)
        XCTAssertEqual(one.numbers.count, TP_SETTINGS); XCTAssertEqual(one.numbers[TP_STYLE], 5); XCTAssertEqual(one.numbers[TP_EVEN], 1)
        XCTAssertEqual(SoundSettings.styles.count, 9); XCTAssertTrue(SoundSettings.presets.allSatisfy { $0.bars.count == 10 })
        XCTAssertTrue(SoundSettings.enough(130, of: 200)); XCTAssertFalse(SoundSettings.enough(30, of: 200)); XCTAssertTrue(SoundSettings.enough(9, of: 12))
    }
    func testKindsOfFiles() {
        XCTAssertEqual(audioKind(Array("OggS....".utf8)), "ogg"); XCTAssertEqual(audioKind([0, 0, 0, 32] + Array("ftypM4A ".utf8)), "m4a"); XCTAssertEqual(audioKind([0xFF, 0xFB, 0x90, 0]), "mp3"); XCTAssertEqual(audioKind([0xFF, 0xF1, 0x50]), "aac")
        XCTAssertNil(audioKind(Array("<!DOCTYPE html>".utf8))); XCTAssertNil(audioKind(Array("{\"error\"".utf8))); XCTAssertNil(audioKind([]))
    }
    func testWithoutAConnectionOnlyWhatIsHerePlays() {
        let songs = (0..<6).map { Song(["name": "s\($0)", "era": "e", "link": "/stream/\($0)"]) }, queue = PlayQueue()
        var played: [String] = [], offline = false
        queue.play = { played.append($0.name) }
        queue.here = { !offline || ["s1", "s4"].contains($0.name) }
        queue.setSongs(songs, ShowRules()); queue.playPlaylist("p", "p", songs, from: songs[0], shuffled: false)
        offline = true; queue.hereChanged()
        XCTAssertEqual(queue.upNext?.name, "s1")
        XCTAssertTrue(queue.next()); XCTAssertTrue(queue.next()); XCTAssertTrue(queue.next())
        XCTAssertEqual(Array(played.prefix(3)), ["s0", "s1", "s4"]); XCTAssertTrue(["s1", "s4"].contains(played[3]))
        offline = false; queue.hereChanged(); XCTAssertEqual(queue.items.map(\.song.name), ["s2", "s3", "s5"]) // what was queued is still there
    }
}
