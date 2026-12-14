import Foundation

struct ArtShape: Equatable {
    enum Kind: String { case rect, ellipse, line, bar, meter, pulse, bitmap }
    let kind: Kind
    let x: Int
    let y: Int
    let a: Int
    let b: Int
    let rgb: UInt32
    let control: String?

    static let maximum = 32
    static let maximumBitmaps = 2

    static func parse(_ line: String, keys: Set<String>) -> ArtShape? {
        let fields = line.split(separator: " ", omittingEmptySubsequences: false)
        guard fields.count == 6 || fields.count == 7,
              let kind = Kind(rawValue: String(fields[0])),
              fields.count == (kind == .bar || kind == .meter || kind == .pulse ? 7 : 6) else { return nil }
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
        if kind == .bitmap {
            guard color.utf8.count == 1536, color.utf8.allSatisfy({ Self.hex($0) }) else { return nil }
            return ArtShape(kind: kind, x: x, y: y, a: a, b: b, rgb: 0, control: color.lowercased())
        }
        guard color.utf8.count == 6, color.utf8.allSatisfy({
            (48...57).contains($0) || (65...70).contains($0) || (97...102).contains($0)
        }), let rgb = UInt32(color, radix: 16) else { return nil }
        let control = kind == .bar || kind == .meter || kind == .pulse ? String(fields[6]) : nil
        if let control {
            if kind == .meter {
                guard ArtTelemetry.valid(control) else { return nil }
            } else if kind == .pulse {
                guard let period = Self.period(control) else { return nil }
                return ArtShape(kind: kind, x: x, y: y, a: a, b: b, rgb: rgb, control: String(period))
            } else if !keys.contains(control) { return nil }
        }
        return ArtShape(kind: kind, x: x, y: y, a: a, b: b, rgb: rgb, control: control)
    }

    private static func hex(_ byte: UInt8) -> Bool {
        (48...57).contains(byte) || (65...70).contains(byte) || (97...102).contains(byte)
    }

    var pixels: [UInt32] {
        guard kind == .bitmap, let control else { return [] }
        let bytes = Array(control.utf8)
        guard bytes.count == 1536 else { return [] }
        return stride(from: 0, to: bytes.count, by: 6).compactMap { offset in
            UInt32(String(decoding: bytes[offset..<(offset + 6)], as: UTF8.self), radix: 16)
        }
    }

    var source: String {
        if kind == .bitmap { return "bitmap \(x) \(y) \(a) \(b) \(control ?? "")" }
        let suffix = control.map { " " + $0 } ?? ""
        return "\(kind.rawValue) \(x) \(y) \(a) \(b) " + String(format: "%06x", rgb) + suffix
    }

    func width(values: [String: Double], telemetry: ArtTelemetry = ArtTelemetry()) -> Double {
        guard kind == .bar || kind == .meter else { return Double(a) }
        guard let control else { return 0 }
        let value = kind == .meter ? telemetry.value(control) : (values[control] ?? 0)
        return Double(a) * ArtTelemetry.unit(value)
    }

    static func period(_ text: String) -> Int? {
        guard !text.isEmpty, text.utf8.allSatisfy({ (48...57).contains($0) }),
              let n = Int(text), (1000...10000).contains(n) else { return nil }
        return n
    }

    // Centered ellipse stays inside its declared rectangle at every phase.
    func pulseScale(milliseconds: Double) -> Double {
        guard kind == .pulse, let control, let period = Self.period(control),
              milliseconds.isFinite, milliseconds >= 0 else { return 0.25 }
        let phase = milliseconds.truncatingRemainder(dividingBy: Double(period)) / Double(period)
        return 0.25 + 0.75 * (1 - abs(2 * phase - 1))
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
            if shape.kind == .bitmap && result.filter({ $0.kind == .bitmap }).count >= maximumBitmaps { return nil }
            result.append(shape)
        }
        return result
    }
}

struct ArtTelemetry {
    var peak = 0.0
    var rms = 0.0
    var spectrum: [Double] = []
    var milliseconds = 0.0

    static func bin(_ key: String) -> Int? {
        guard key.hasPrefix("fft:") else { return nil }
        let digits = key.dropFirst(4)
        guard !digits.isEmpty, digits.utf8.allSatisfy({ (48...57).contains($0) }),
              let n = Int(digits), (0...512).contains(n) else { return nil }
        return n
    }

    static func valid(_ key: String) -> Bool {
        key == "peak" || key == "rms" || bin(key) != nil
    }

    static func unit(_ value: Double) -> Double {
        value.isFinite ? min(1, max(0, value)) : 0
    }

    func value(_ key: String) -> Double {
        if key == "peak" { return Self.unit(peak) }
        if key == "rms" { return Self.unit(rms) }
        guard let index = Self.bin(key), spectrum.count == 513 else { return 0 }
        return Self.unit(spectrum[index])
    }
}
