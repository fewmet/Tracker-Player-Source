import Foundation
import XCTest
@testable import Core

/** Customize must follow the site's rules (tools/design.mjs saves its answers). */
final class DesignTests: XCTestCase {
    let answers = parseJSON(try! String(contentsOfFile: ProcessInfo.processInfo.environment["DESIGN_ANSWERS"]!, encoding: .utf8)) as! JSON
    func testColors() {
        func colors(_ raw: Any?) -> DesignColors { let set = raw as! [String: String]; return DesignColors(accent: set["accent"]!, bg: set["bg"]!, text: set["text"]!, panel: set["panel"]!) }
        for one in answers["colors"] as! [JSON] {
            let from = colors(one["from"])
            XCTAssertEqual(colors(one["to"]), readable(from))
            XCTAssertEqual(one["ink"] as! String, inkOn(from.accent))
            XCTAssertEqual(one["blend"] as! String, blend(from.accent, from.bg, 0.35))
        }
    }
    func testSaved() throws {
        for (i, one) in (answers["states"] as! [JSON]).enumerated() {
            let mine = Design.shared.clean(one["from"])
            let wanted = try JSONDecoder().decode(DesignState.self, from: JSONSerialization.data(withJSONObject: one["to"]!))
            XCTAssertEqual(wanted, mine, "\(i)")
            XCTAssertEqual(mine, Design.shared.clean(try JSONSerialization.jsonObject(with: JSONEncoder().encode(mine))), "read back \(i)")
        }
    }
    /** Every design here against every one in the account, with the answers of the site's own sync. */
    func testMeetings() throws {
        let file = URL(fileURLWithPath: ProcessInfo.processInfo.environment["DESIGN_ANSWERS"]!).deletingLastPathComponent().appendingPathComponent("design-sync.json")
        let all = parseJSON(try String(contentsOf: file, encoding: .utf8)) as! JSON, now = (all["now"] as! NSNumber).doubleValue
        func read<T: Decodable>(_ raw: Any?) throws -> T { try JSONDecoder().decode(T.self, from: JSONSerialization.data(withJSONObject: raw!)) }
        let designs = all["designs"] as! [JSON], device: DesignLyrics = try read(all["device"]), cases = all["cases"] as! [JSON]
        XCTAssertGreaterThan(cases.count, 300)
        for (i, one) in cases.enumerated() {
            var said = one["reply"] as! JSON
            if let there = said["there"] as? NSNumber { said["design"] = designs[there.intValue].merging(said["lyrics"].map { ["lyrics": $0] } ?? [:]) { $1 } }
            let sync: DesignSync = try read((all["syncs"] as! [Any])[(one["sync"] as! NSNumber).intValue])
            let mine = Design.shared.meet(Design.shared.clean(designs[(one["state"] as! NSNumber).intValue]), sync, user: all["user"] as! String, hasLyrics: one["own"] as! Bool, DesignReply(jsonText(said))!, now: now)
            let to = one["to"] as! JSON, lyrics = DesignLyrics(cover: mine.lyrics?.cover ?? device.cover, size: mine.lyrics?.size ?? device.size, shimmer: mine.lyrics?.shimmer ?? device.shimmer, sparks: mine.lyrics?.sparks ?? device.sparks)
            XCTAssertEqual(try read(to["state"]) as DesignState, mine.state, "state \(i)")
            XCTAssertEqual(try read(to["sync"]) as DesignSync, mine.sync, "sync \(i)")
            XCTAssertEqual(try read(to["lyrics"]) as DesignLyrics, lyrics, "lyrics \(i)")
            XCTAssertEqual(to["send"] as! Bool, mine.send, "send \(i)")
            let sent = parseJSON(designUpload(mine.state, lyrics, mine.sync, now: now).text) as! JSON
            XCTAssertEqual(mine.state, Design.shared.clean(sent["design"]), "upload \(i)")
            let kept = try JSONSerialization.jsonObject(with: designFile(mine.state, mine.sync))
            XCTAssertEqual(mine.state, Design.shared.clean(kept), "kept \(i)")
            XCTAssertEqual(mine.sync, designSync(inFile: kept), "kept \(i)")
        }
    }
    func testSent() {
        var state = DesignState()
        state.mine = [DesignSet(look: Design.shared.themes[1])]
        let at = DesignSync(user: "a", rev: 4, changed: 50, mine: ["x"]), id = Design.shared.themes[1].id
        XCTAssertEqual(DesignSync(user: "a", rev: 5, mine: [id]), at.sent(state, at: at, rev: 5))
        var later = at
        later.changed = 60
        XCTAssertEqual(DesignSync(user: "a", rev: 5, changed: 60, mine: [id]), later.sent(state, at: at, rev: 5))
        XCTAssertEqual(DesignSync(), designSync(inFile: ["v": 1])) // a design saved before there was a sync
    }
    func testEveryButtonHasADrawing() {
        for theme in Design.shared.themes { for slot in Design.shared.slots {
            let base = Design.shared.base(slot.id, nil, theme)
            XCTAssertTrue(base.t == "style" || Design.shared.shape(base.v!) != nil, "\(theme.id) \(slot.id)")
        } }
    }
    func testPaths() {
        // a circle out of two arcs: every point of it lies 10 from its middle
        var at = (0.0, 0.0)
        for step in svgPath("M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0z") {
            switch step {
            case .move(let x, let y): at = (x, y)
            case .curve(let a, let b, let c, let d, let e, let f):
                for n in 1...8 {
                    let t = Double(n) / 8, u = 1 - t, k = (u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t)
                    XCTAssertEqual(10, hypot(k.0 * at.0 + k.1 * a + k.2 * c + k.3 * e - 12, k.0 * at.1 + k.1 * b + k.2 * d + k.3 * f - 12), accuracy: 0.01)
                }
                at = (e, f)
            default: break
            }
        }
        XCTAssertEqual([.move(1, 2), .line(4, 6), .line(4, 1), .line(0, 1), .close, .move(2, 3)], svgPath("m1 2 3,4V1H0z m1 1"))
        XCTAssertEqual(svgPath("M0 0A5 5 0 0 1 10 0"), svgPath("M0 0a5 5 0 0110 0"))
        XCTAssertEqual([.move(0, 0), .curve(1, 1, 2, 1, 3, 0), .curve(4, -1, 5, -1, 6, 0)], svgPath("M0 0C1 1 2 1 3 0S5-1 6 0"))
        // every drawing is read to its end and stays near its own box
        let design = Design.shared
        let all = design.slots.flatMap { slot in slot.shapes.map { ($0, slot.size) } } + design.shapes.flatMap { $0.shapes.map { ($0, 24) } } + (Array(design.rings.values) + [design.bell]).map { (Drawing(d: $0, fill: true, stroke: 0, round: false, joined: false, even: nil, m: nil), 24) }
        for (one, size) in all {
            let steps = svgPath(one.d), letters = one.d.filter { "zZ".contains($0) }.count
            XCTAssertEqual(letters, steps.filter { $0 == .close }.count, one.d)
            XCTAssertTrue(steps.count > 1, one.d)
            for step in steps {
                var points: [(Double, Double)] = []
                switch step { case .move(let x, let y), .line(let x, let y): points = [(x, y)]; case .curve(_, _, _, _, let x, let y): points = [(x, y)]; case .close: break }
                for (x, y) in points {
                    let m = one.m ?? [1, 0, 0, 1, 0, 0], px = m[0] * x + m[2] * y + m[4], py = m[1] * x + m[3] * y + m[5]
                    XCTAssertTrue((-1...size + 1).contains(px) && (-1...size + 1).contains(py), "\(px) \(py) \(one.d)")
                }
            }
        }
    }
}
