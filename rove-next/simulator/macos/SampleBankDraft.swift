import Foundation

struct SampleAsset: Identifiable, Hashable {
    let id: String
    let checksum: String
    let rate: Int
    let frames: Int

    static func parse(_ row: [String]) -> SampleAsset? {
        guard row.count == 6, row[0] == "asset", SampleBankDraft.validID(row[1]),
              row[2].count == 16, UInt64(row[2], radix: 16) != nil,
              let bytes = Int(row[3]), (1...8454144).contains(bytes),
              let rate = Int(row[4]), (8000...192000).contains(rate),
              let frames = Int(row[5]), (1...1048576).contains(frames) else { return nil }
        return SampleAsset(id: row[1], checksum: row[2], rate: rate, frames: frames)
    }
}

struct SampleZone: Identifiable {
    let id = UUID()
    let asset: SampleAsset
    var root = 60
    var low = 0
    var high = 127
    var velocityLow = 1
    var velocityHigh = 127
    var cents = 0.0
    var gain = 1.0
    var pan = 0.0
    var attack = 2.0
    var release = 150.0
    var mode = "gate"
    var start = 0
    var end: Int

    init(asset: SampleAsset) {
        self.asset = asset
        end = asset.frames
    }

    var valid: Bool {
        (0...127).contains(root) && (0...127).contains(low) && (low...127).contains(high)
            && (1...127).contains(velocityLow) && (velocityLow...127).contains(velocityHigh)
            && (-1200...1200).contains(cents) && (0...2).contains(gain) && (-1...1).contains(pan)
            && (0...10000).contains(attack) && (0...10000).contains(release)
            && ["gate", "oneshot", "loop"].contains(mode)
            && (mode != "loop" || (start >= 0 && start < end && end <= asset.frames))
    }

    var row: String {
        let fields = [asset.id, String(root), String(low), String(high),
                      String(velocityLow), String(velocityHigh), String(cents), String(gain),
                      String(pan), String(attack), String(release), mode,
                      String(mode == "loop" ? start : 0), String(mode == "loop" ? end : 0)]
        return "zone " + fields.joined(separator: " ")
    }
}

struct SampleBankDraft {
    var id = "sample_instrument"
    var title = "Sample Instrument"
    var release = 1
    var gain = 0.8
    var zones: [SampleZone] = []

    static func validID(_ value: String) -> Bool {
        let bytes = Array(value.utf8)
        return (1...64).contains(bytes.count) && bytes.first.map { (97...122).contains($0) } == true
            && bytes.allSatisfy { (97...122).contains($0) || (48...57).contains($0) || $0 == 95 }
    }

    func source() -> String? {
        guard Self.validID(id), !title.isEmpty, title.utf8.count <= 80,
              title == title.trimmingCharacters(in: .whitespacesAndNewlines),
              title.unicodeScalars.allSatisfy({ !CharacterSet.controlCharacters.contains($0) }),
              release > 0, release <= Int(UInt32.max), (0...1).contains(gain),
              (1...16).contains(zones.count), zones.allSatisfy(\.valid) else { return nil }
        var assets: [String: SampleAsset] = [:]
        for zone in zones {
            if let existing = assets[zone.asset.id], existing != zone.asset { return nil }
            assets[zone.asset.id] = zone.asset
        }
        guard assets.values.reduce(0, { $0 + $1.frames }) <= 4194304 else { return nil }
        var lines = ["ROVE-AUTHOR 1", "id " + id, "release " + String(release),
                     "title " + title, "icon synth", "engine sample_bank",
                     "default gain=" + String(gain), "bank", "ROVE-SAMPLE-BANK 1"]
        for asset in assets.values.sorted(by: { $0.id < $1.id }) {
            lines.append("asset \(asset.id) \(asset.checksum)")
        }
        lines += zones.map(\.row) + ["end"]
        return lines.joined(separator: "\n") + "\n"
    }
}

struct SampleWaveform {
    let points: [(Double, Double)]
    static func parse(_ rows: [[String]], asset: SampleAsset) -> SampleWaveform? {
        guard let header = rows.first, header.count == 4, header[0] == "waveform",
              Int(header[1]) == asset.rate, Int(header[2]) == asset.frames,
              let count = Int(header[3]), count == min(256, asset.frames),
              rows.count == count + 1 else { return nil }
        var points: [(Double, Double)] = []
        for row in rows.dropFirst() {
            guard row.count == 3, row[0] == "point", let lo = Double(row[1]),
                  let hi = Double(row[2]), (-1...0).contains(lo), (0...1).contains(hi) else { return nil }
            points.append((lo, hi))
        }
        return SampleWaveform(points: points)
    }
}
