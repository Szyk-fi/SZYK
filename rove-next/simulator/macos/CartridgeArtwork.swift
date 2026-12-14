import Foundation

struct ArtShape: Equatable {
    enum Kind: String { case rect, ellipse, line, bar }
    let kind: Kind
    let x: Int
    let y: Int
    let a: Int
    let b: Int
    let rgb: UInt32
    let control: String?

    static let maximum = 32

    static func parse(_ line: String, keys: Set<String>) -> ArtShape? {
        let fields = line.split(separator: " ", omittingEmptySubsequences: false)
        guard fields.count == 6 || fields.count == 7,
              let kind = Kind(rawValue: String(fields[0])),
              fields.count == (kind == .bar ? 7 : 6) else { return nil }
        var coords: [Int] = []
        for field in fields[1...4] {
            guard !field.isEmpty, field.utf8.allSatisfy({ (48...57).contains($0) }),
                  let n = Int(field), (0...1000).contains(n) else { return nil }
            coords.append(n)
        }
        let x = coords[0], y = coords[1], a = coords[2], b = coords[3]
        if kind == .line {
            guard x != a || y != b else { return nil }
        } else {
            guard a > 0, b > 0, x + a <= 1000, y + b <= 1000 else { return nil }
        }
        let color = fields[5]
        guard color.utf8.count == 6, color.utf8.allSatisfy({
            (48...57).contains($0) || (65...70).contains($0) || (97...102).contains($0)
        }), let rgb = UInt32(color, radix: 16) else { return nil }
        let control = kind == .bar ? String(fields[6]) : nil
        if let control, !keys.contains(control) { return nil }
        return ArtShape(kind: kind, x: x, y: y, a: a, b: b, rgb: rgb, control: control)
    }

    var source: String {
        let suffix = control.map { " " + $0 } ?? ""
        return "\(kind.rawValue) \(x) \(y) \(a) \(b) " + String(format: "%06x", rgb) + suffix
    }

    func width(values: [String: Double]) -> Double {
        guard kind == .bar else { return Double(a) }
        guard let control, let value = values[control], value.isFinite else { return 0 }
        return Double(a) * min(1, max(0, value))
    }

    static func scene(_ text: String, keys: Set<String>) -> [ArtShape]? {
        guard text.utf8.count <= 65536 else { return nil }
        if text.isEmpty { return [] }
        var lines = text.components(separatedBy: "\n")
        if lines.last == "" { lines.removeLast() }
        guard lines.count <= maximum, !lines.isEmpty else { return nil }
        var result: [ArtShape] = []
        for line in lines {
            guard let shape = parse(line, keys: keys) else { return nil }
            result.append(shape)
        }
        return result
    }
}
