import Foundation

struct RhythmGenerator: Equatable {
    var steps = 16
    var hits = 4
    var rotation = 0
    var chance = 1.0
    var accent = 0.25
    var ratchet = 0.0
    var nudge = 0.0
    var human = 0.1

    var valid: Bool {
        (1...32).contains(steps) && (0...steps).contains(hits)
            && (0..<steps).contains(rotation)
            && [chance, accent, ratchet, nudge, human].allSatisfy { (0...1).contains($0) }
    }
}

struct RhythmTexture: Equatable {
    var rate = 0.5
    var scatter = 0.3
    var swell = 0.0
}

struct RhythmLane: Equatable {
    let a: RhythmGenerator
    let b: RhythmGenerator
    let mode: Int
    let recorded: UInt32
    let accents: UInt32
}

struct RhythmConfiguration: Equatable {
    let bpm: Double
    let swing: Int
    let seed: UInt32
    let morph: Double
    let density: Double
    let chaos: Double
    let tension: Double
    let lanes: [RhythmLane]
    let textures: [RhythmTexture]

    private struct Reader {
        var bytes: [UInt8]
        var cursor = 0

        mutating func integer(_ count: Int) -> UInt64? {
            guard count > 0, count <= 8, cursor <= bytes.count - count else { return nil }
            var value: UInt64 = 0
            for index in 0..<count {
                value |= UInt64(bytes[cursor + index]) << (8 * index)
            }
            cursor += count
            return value
        }

        mutating func normalized() -> Double? {
            guard let bits = integer(4) else { return nil }
            let value = Double(Float(bitPattern: UInt32(bits)))
            return (0...1).contains(value) ? value : nil
        }

        mutating func generator() -> RhythmGenerator? {
            guard let steps = integer(1), let hits = integer(1), let rot = integer(1),
                  let chance = normalized(), let accent = normalized(), let ratchet = normalized(),
                  let nudge = normalized(), let human = normalized() else { return nil }
            let g = RhythmGenerator(steps: Int(steps), hits: Int(hits), rotation: Int(rot),
                                    chance: chance, accent: accent, ratchet: ratchet,
                                    nudge: nudge, human: human)
            return g.valid ? g : nil
        }
    }

    private static func bytes(_ text: Substring, count: Int) -> [UInt8]? {
        let ascii = Array(text.utf8)
        guard ascii.count == count * 2 else { return nil }
        func digit(_ b: UInt8) -> UInt8? {
            if (48...57).contains(b) { return b - 48 }
            if (97...102).contains(b) { return b - 87 }
            if (65...70).contains(b) { return b - 55 }
            return nil
        }
        var result: [UInt8] = []
        result.reserveCapacity(count)
        for i in stride(from: 0, to: ascii.count, by: 2) {
            guard let hi = digit(ascii[i]), let lo = digit(ascii[i + 1]) else { return nil }
            result.append(hi * 16 + lo)
        }
        return result
    }

    static func parse(_ scene: Substring, _ texture: Substring) -> RhythmConfiguration? {
        guard let data = bytes(scene, count: 478), let extra = bytes(texture, count: 96),
              Array(data.prefix(8)) == Array("ROVE-R01".utf8) else { return nil }
        var input = Reader(bytes: data, cursor: 8)
        guard let bpmBits = input.integer(8), let swing = input.integer(2), swing <= 120,
              let seed = input.integer(4), let morph = input.normalized(),
              let density = input.normalized(), let chaos = input.normalized(),
              let tension = input.normalized() else { return nil }
        let bpm = Double(bitPattern: bpmBits)
        guard (20...300).contains(bpm) else { return nil }
        var lanes: [RhythmLane] = []
        for _ in 0..<8 {
            guard let a = input.generator(), let b = input.generator(), let mode = input.integer(1),
                  mode <= 2, let recorded = input.integer(4), let accents = input.integer(4),
                  accents & ~recorded == 0 else { return nil }
            lanes.append(RhythmLane(a: a, b: b, mode: Int(mode),
                                    recorded: UInt32(recorded), accents: UInt32(accents)))
        }
        var t = Reader(bytes: extra)
        var textures: [RhythmTexture] = []
        for _ in 0..<8 {
            guard let rate = t.normalized(), let scatter = t.normalized(),
                  let swell = t.normalized() else { return nil }
            textures.append(RhythmTexture(rate: rate, scatter: scatter, swell: swell))
        }
        guard input.cursor == data.count, t.cursor == extra.count else { return nil }
        return RhythmConfiguration(bpm: bpm, swing: Int(swing), seed: UInt32(seed), morph: morph,
            density: density, chaos: chaos, tension: tension, lanes: lanes, textures: textures)
    }
}

struct SessionRhythm {
    let targets: [UInt64]
    let id: UInt64?
    let running: Bool
    let frame: UInt64
    let beat: Double
    let overflow: Bool
    let configuration: RhythmConfiguration?

    static func parse(_ line: String) -> SessionRhythm? {
        let sections = line.split(separator: "|", omittingEmptySubsequences: false)
        guard sections.count == 3 else { return nil }
        let f = sections[0].split(separator: " ")
        guard f.count >= 3, f[0] == "ok", f[1] == "rhythm-status" else { return nil }
        let ids = sections[1].split(separator: " ")
        let targets = ids.compactMap { UInt64($0) }
        guard targets.count == ids.count, targets.count <= 16,
              Set(targets).count == targets.count else { return nil }
        let config = sections[2].split(separator: " ")
        if f.count == 3, f[2] == "-", config.isEmpty {
            return SessionRhythm(targets: targets, id: nil, running: false, frame: 0,
                                 beat: 0, overflow: false, configuration: nil)
        }
        guard f.count == 12, let id = UInt64(f[2]), targets.contains(id),
              ["0", "1"].contains(f[3]), let frame = UInt64(f[4]),
              let beat = Double(f[5]), (0...Double(UInt64.max)).contains(beat),
              let bpm = Double(f[6]), let morph = Double(f[7]), let density = Double(f[8]),
              let chaos = Double(f[9]), let tension = Double(f[10]), ["0", "1"].contains(f[11]),
              config.count == 2, let scene = RhythmConfiguration.parse(config[0], config[1]),
              bpm == scene.bpm, Float(morph) == Float(scene.morph),
              Float(density) == Float(scene.density), Float(chaos) == Float(scene.chaos),
              Float(tension) == Float(scene.tension) else { return nil }
        return SessionRhythm(targets: targets, id: id, running: f[3] == "1", frame: frame,
                             beat: beat, overflow: f[11] == "1", configuration: scene)
    }
}
