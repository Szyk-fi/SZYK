import Foundation

@main
struct RhythmDraftTests {
    static func main() {
        func little(_ value: UInt64, _ count: Int) -> [UInt8] {
            (0..<count).map { UInt8(truncatingIfNeeded: value >> ($0 * 8)) }
        }
        func float(_ value: Float) -> [UInt8] {
            little(UInt64(value.bitPattern), 4)
        }
        func hex(_ bytes: [UInt8]) -> String {
            bytes.map { String(format: "%02x", $0) }.joined()
        }
        var scene = Array("ROVE-R01".utf8)
        scene += little(Double(120).bitPattern, 8)
        scene += little(40, 2)
        scene += little(23, 4)
        for v in [Float(0.0), 0.5, 0.2, 0.3] { scene += float(v) }
        let gen = [UInt8(16), 4, 0] + [Float(1), 0.25, 0, 0, 0.1].flatMap(float)
        for _ in 0..<8 { scene += gen + gen + [0] + little(0, 8) }
        let texture = Array(repeating: [Float(0.5), 0.3, 0].flatMap(float), count: 8).flatMap { $0 }
        precondition(scene.count == 478 && texture.count == 96)
        let line = "ok rhythm-status 2 1 128 0.01 120 0 0.5 0.2 0.3 0 | 2 | " + hex(scene) + " " + hex(texture)
        let status = SessionRhythm.parse(line)!
        precondition(status.running && status.id == 2 && status.frame == 128)
        precondition(status.configuration?.lanes[0].a.hits == 4)
        precondition(status.configuration?.swing == 40)
        let unbound = SessionRhythm.parse("ok rhythm-status - | 2 |")!
        precondition(unbound.id == nil && unbound.targets == [2])
        precondition(SessionRhythm.parse(line.replacingOccurrences(of: "| 2 |", with: "| 3 |")) == nil)
        precondition(SessionRhythm.parse(String(line.dropLast())) == nil)
        precondition(SessionRhythm.parse(line.replacingOccurrences(of: "120 0 0.5", with: "121 0 0.5")) == nil)
    }
}
