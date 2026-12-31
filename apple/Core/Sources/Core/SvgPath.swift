import Foundation

public enum PathStep: Equatable, Sendable {
    case move(Double, Double), line(Double, Double), curve(Double, Double, Double, Double, Double, Double), close
}

/** The steps of an SVG path. Bends of every kind come out as cubic curves. A path that makes no sense ends where it stops making sense. */
public func svgPath(_ text: String) -> [PathStep] {
    let s = Array(text.utf8)
    var i = 0, out: [PathStep] = [], x = 0.0, y = 0.0, startX = 0.0, startY = 0.0
    var bend: (Double, Double)?, cubic = false // the last control point, which S and T mirror
    func gap() { while i < s.count, s[i] == 32 || s[i] == 44 || (9...13).contains(s[i]) { i += 1 } }
    func digit(_ at: Int) -> Bool { at < s.count && (48...57).contains(s[at]) }
    func number() -> Double? {
        gap()
        let from = i
        if i < s.count, s[i] == 45 || s[i] == 43 { i += 1 }
        while digit(i) { i += 1 }
        if i < s.count, s[i] == 46 { i += 1; while digit(i) { i += 1 } }
        if i < s.count, s[i] == 101 || s[i] == 69 { let sign = i + 1 < s.count && (s[i + 1] == 45 || s[i + 1] == 43) ? 1 : 0; if digit(i + 1 + sign) { i += 1 + sign; while digit(i) { i += 1 } } }
        return Double(String(decoding: s[from..<i], as: UTF8.self))
    }
    /** The two flags of an arc may be written against what follows: "a1 1 0 013 4". */
    func flag() -> Bool? { gap(); guard i < s.count, s[i] == 48 || s[i] == 49 else { return nil }; i += 1; return s[i - 1] == 49 }
    func curve(_ a: Double, _ b: Double, _ c: Double, _ d: Double, _ e: Double, _ f: Double) { out.append(.curve(a, b, c, d, e, f)); x = e; y = f }
    func quad(_ a: Double, _ b: Double, _ e: Double, _ f: Double) { curve(x + (a - x) * 2 / 3, y + (b - y) * 2 / 3, e + (a - e) * 2 / 3, f + (b - f) * 2 / 3, e, f) }
    func arc(_ rx0: Double, _ ry0: Double, _ turn: Double, _ large: Bool, _ sweep: Bool, _ ex: Double, _ ey: Double) {
        if ex == x && ey == y { return }
        var rx = abs(rx0), ry = abs(ry0)
        if rx == 0 || ry == 0 { out.append(.line(ex, ey)); x = ex; y = ey; return }
        let t = turn * .pi / 180, cosT = cos(t), sinT = sin(t), dx = (x - ex) / 2, dy = (y - ey) / 2
        let px = cosT * dx + sinT * dy, py = cosT * dy - sinT * dx, over = px * px / (rx * rx) + py * py / (ry * ry)
        if over > 1 { rx *= over.squareRoot(); ry *= over.squareRoot() }
        let under = rx * rx * py * py + ry * ry * px * px
        let k = (large == sweep ? -1 : 1) * max(0, (rx * rx * ry * ry - under) / under).squareRoot()
        let cx = k * rx * py / ry, cy = -k * ry * px / rx
        let midX = cosT * cx - sinT * cy + (x + ex) / 2, midY = sinT * cx + cosT * cy + (y + ey) / 2
        let from = atan2((py - cy) / ry, (px - cx) / rx)
        var sweepBy = atan2((-py - cy) / ry, (-px - cx) / rx) - from
        if sweep, sweepBy < 0 { sweepBy += 2 * .pi } else if !sweep, sweepBy > 0 { sweepBy -= 2 * .pi }
        let parts = max(1, Int((abs(sweepBy) / (.pi / 2) - 1e-9).rounded(.up))), step = sweepBy / Double(parts), h = 4 / 3 * tan(step / 4)
        func at(_ u: Double, _ v: Double) -> (Double, Double) { (midX + cosT * rx * u - sinT * ry * v, midY + sinT * rx * u + cosT * ry * v) }
        for n in 0..<parts {
            let a = from + Double(n) * step, b = a + step
            let one = at(cos(a) - h * sin(a), sin(a) + h * cos(a)), two = at(cos(b) + h * sin(b), sin(b) - h * cos(b)), end = n == parts - 1 ? (ex, ey) : at(cos(b), sin(b))
            curve(one.0, one.1, two.0, two.1, end.0, end.1)
        }
    }

    var command: UInt8 = 0
    while true {
        gap()
        if i >= s.count { return out }
        if s[i] >= 65, s[i] != 101, s[i] != 69 { command = s[i]; i += 1; if command | 32 == 122 { out.append(.close); x = startX; y = startY; bend = nil; command = 0; continue } }
        let near = command >= 97, ox = near ? x : 0, oy = near ? y : 0
        switch command | 32 {
        case 109: // m
            guard let a = number(), let b = number() else { return out }
            x = ox + a; y = oy + b; startX = x; startY = y; out.append(.move(x, y)); bend = nil
            command = near ? 108 : 76 // more pairs after a move are lines
        case 108, 104, 118: // l h v
            guard let a = number() else { return out }
            switch command | 32 { case 104: x = ox + a; case 118: y = oy + a; default: guard let b = number() else { return out }; x = ox + a; y = oy + b }
            out.append(.line(x, y)); bend = nil
        case 99: // c
            guard let a = number(), let b = number(), let c = number(), let d = number(), let e = number(), let f = number() else { return out }
            curve(ox + a, oy + b, ox + c, oy + d, ox + e, oy + f); bend = (ox + c, oy + d); cubic = true
        case 115: // s
            guard let c = number(), let d = number(), let e = number(), let f = number() else { return out }
            let first = cubic ? bend.map { (2 * x - $0.0, 2 * y - $0.1) } ?? (x, y) : (x, y)
            curve(first.0, first.1, ox + c, oy + d, ox + e, oy + f); bend = (ox + c, oy + d); cubic = true
        case 113: // q
            guard let a = number(), let b = number(), let e = number(), let f = number() else { return out }
            quad(ox + a, oy + b, ox + e, oy + f); bend = (ox + a, oy + b); cubic = false
        case 116: // t
            guard let e = number(), let f = number() else { return out }
            let first = !cubic ? bend.map { (2 * x - $0.0, 2 * y - $0.1) } ?? (x, y) : (x, y)
            quad(first.0, first.1, ox + e, oy + f); bend = first; cubic = false
        case 97: // a
            guard let rx = number(), let ry = number(), let turn = number(), let large = flag(), let sweep = flag(), let e = number(), let f = number() else { return out }
            arc(rx, ry, turn, large, sweep, ox + e, oy + f); bend = nil
        default: return out
        }
    }
}
