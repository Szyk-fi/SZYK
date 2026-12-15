import Foundation

// Trusted operator process; the cartridge never receives these handles.
final class SessionPipe {
    private let process = Process()
    private let input = Pipe()
    private let output = Pipe()
    private let worker = DispatchQueue(label: "rove.session.operator", qos: .userInitiated)
    private var pending = Data()

    init(runtime: String, store: String, checkpoints: String) throws {
        process.executableURL = URL(fileURLWithPath: runtime)
        process.arguments = ["host", store, checkpoints]
        process.environment = runtimeEnvironment(store: store)
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.standardError
        try process.run()
    }

    private func readLine(maxBytes: Int) throws -> String {
        while true {
            if let end = pending.firstIndex(of: 10) {
                guard pending.distance(from: pending.startIndex, to: end) < maxBytes, let line = String(data: pending[..<end], encoding: .utf8) else {
                    throw HostError(message: "Invalid session response")
                }
                pending.removeSubrange(...end)
                return line
            }
            guard pending.count < maxBytes,
                  let bytes = try output.fileHandleForReading.read(upToCount: 4096),
                  !bytes.isEmpty else {
                throw HostError(message: "Session process ended or returned an oversized response")
            }
            pending.append(bytes)
        }
    }

    func request(_ commands: [String], completion: @escaping (Result<[String], Error>) -> Void) {
        worker.async { [self] in
            let result = Result {
                guard commands.count <= 11 else { throw HostError(message: "Too many session commands") }
                var replies: [String] = []
                for command in commands {
                    guard command.utf8.count < 4096, !command.contains("\n"), !command.contains("\r") else {
                        throw HostError(message: "Invalid session command")
                    }
                    try input.fileHandleForWriting.write(contentsOf: Data((command + "\n").utf8))
                    replies.append(try readLine(maxBytes: ["visual", "mod-patches"].contains(command) ? 65536 : 8192))
                }
                return replies
            }
            DispatchQueue.main.async { completion(result) }
        }
    }

    func stop() {
        if process.isRunning { process.terminate() }
        worker.async { [self] in
            try? input.fileHandleForWriting.close()
            try? output.fileHandleForReading.close()
            process.waitUntilExit()
        }
    }
}

struct SessionStrip: Identifiable {
    let id: UInt64
    let package: String
    let release: String
    let running: Bool
    let level: Double
    let mute: Bool
    let solo: Bool
    let peak: Double
}

/// Integer selectors retain their exact raw values; -1 is FM inheritance.
struct IntegerControlRange {
    let low: Int
    let high: Int

    init?(low: Int, high: Int) {
        guard low >= -1, high <= 99, high > low else { return nil }
        self.low = low
        self.high = high
    }

    var step: Double { 1 / Double(high - low) }

    func raw(_ normalized: Double) -> Int {
        let value = normalized.isFinite ? min(1, max(0, normalized)) : 0
        return Int((Double(low) + Double(high - low) * value).rounded())
    }

    func display(_ normalized: Double) -> String {
        let value = raw(normalized)
        return value == -1 ? "INHERIT" : String(value)
    }

    func adjust(_ normalized: Double, by delta: Int) -> Double {
        // Divide rather than multiply by a rounded reciprocal: both endpoints
        // must be exact, including the 49-step transpose range.
        let boundedDelta = min(high - low, max(low - high, delta))
        let target = min(high, max(low, raw(normalized) + boundedDelta))
        return Double(target - low) / Double(high - low)
    }
}

/// A load is confirmed only by the exact target-instance acknowledgement.
enum FmLoadReply: Equatable {
    case loaded
    case rejected(String)
    case uncertain

    static func parse(_ line: String, instance: UInt64) -> Self {
        if line == "ok fm-loaded \(instance)" { return .loaded }
        if line.hasPrefix("error "), !line.dropFirst(6).isEmpty {
            return .rejected(String(line.dropFirst(6)))
        }
        return .uncertain
    }
}

/// Six-operator potential routing, supplied by the trusted engine.
struct FmRouting {
    let algorithm: Int
    let feedback: Int
    let inherited: Bool
    let carriers: Int
    let selfFeedback: Int
    let inputs: [Int]

    static func parse(_ token: Substring) -> FmRouting? {
        guard token.hasPrefix("@fm=") else { return nil }
        let fields = token.dropFirst(4).split(separator: ":", omittingEmptySubsequences: false)
        let values = fields.compactMap { Int($0) }
        guard fields.count == 11, values.count == 11,
              (0...31).contains(values[0]), (0...7).contains(values[1]),
              (0...1).contains(values[2]), (1...63).contains(values[3]),
              (0...63).contains(values[4]), values[4].nonzeroBitCount <= 1 else { return nil }
        let inputs = Array(values.dropFirst(5))
        for (index, input) in inputs.enumerated() {
            guard input >= 0, input < (1 << index) else { return nil }
        }
        return FmRouting(algorithm: values[0], feedback: values[1], inherited: values[2] == 1,
                         carriers: values[3], selfFeedback: values[4], inputs: inputs)
    }

    func connects(from source: Int, to destination: Int) -> Bool {
        guard (0..<6).contains(source), inputs.indices.contains(destination) else { return false }
        return inputs[destination] & (1 << source) != 0
    }

    func carrier(_ index: Int) -> Bool { (0..<6).contains(index) && carriers & (1 << index) != 0 }
    func loops(_ index: Int) -> Bool { (0..<6).contains(index) && selfFeedback & (1 << index) != 0 }
}

/// Raw DX7 envelope targets; inheritance is separate from the resolved value.
struct FmEnvelope {
    let operatorNumber: Int
    let inherited: Int
    let rates: [Int]
    let levels: [Int]

    static func parse(_ token: Substring) -> FmEnvelope? {
        guard token.hasPrefix("@eg=") else { return nil }
        let fields = token.dropFirst(4).split(separator: ":", omittingEmptySubsequences: false)
        let values = fields.compactMap { Int($0) }
        guard fields.count == 10, values.count == 10,
              (0...6).contains(values[0]), (0...255).contains(values[1]),
              values.dropFirst(2).allSatisfy({ (0...99).contains($0) }) else { return nil }
        return FmEnvelope(operatorNumber: values[0], inherited: values[1],
                          rates: Array(values[2..<6]), levels: Array(values[6..<10]))
    }

    var title: String { operatorNumber == 0 ? "PITCH ENVELOPE" : "OP \(operatorNumber) ENVELOPE" }

    func key(_ slot: Int) -> String {
        let prefix = operatorNumber == 0 ? "pitch_" : "op\(operatorNumber)_"
        return prefix + (slot < 4 ? "rate" : "level") + String(slot % 4 + 1)
    }

    func inherits(_ slot: Int) -> Bool {
        (0..<8).contains(slot) && inherited & (1 << slot) != 0
    }

    func raw(_ slot: Int) -> Int {
        guard (0..<8).contains(slot) else { return 0 }
        return slot < 4 ? rates[slot] : levels[slot - 4]
    }
}

struct SessionViewState {
    let generation: UInt64
    let instance: UInt64
    let page: Int
    let bank: Int
    let width: Int
    let height: Int
    let controls: [(String, Double)]
    let integerRanges: [String: IntegerControlRange]
    let fm: FmRouting?
    let envelope: FmEnvelope?

    static func parse(_ line: String) -> SessionViewState? {
        let f = line.split(separator: " ")
        guard f.count >= 8, f.count <= 18, f[0] == "ok", ["view", "view-detail"].contains(String(f[1])),
              let generation = UInt64(f[2]), let instance = UInt64(f[3]),
              let page = Int(f[4]), page >= 0, let bank = Int(f[5]), bank >= 0,
              let width = Int(f[6]), let height = Int(f[7]),
              (width == 1920 && height == 1080) || (width == 1080 && height == 1920) else { return nil }
        var values: [(String, Double)] = []
        var ranges: [String: IntegerControlRange] = [:]
        var fm: FmRouting?
        var envelope: FmEnvelope?
        for field in f.dropFirst(8) {
            if field.hasPrefix("@fm=") {
                guard f[1] == "view-detail", fm == nil, let route = FmRouting.parse(field) else { return nil }
                fm = route
                continue
            }
            if field.hasPrefix("@eg=") {
                guard f[1] == "view-detail", envelope == nil,
                      let shape = FmEnvelope.parse(field) else { return nil }
                envelope = shape
                continue
            }
            guard values.count < 8 else { return nil }
            let pair = field.split(separator: "=", omittingEmptySubsequences: false)
            guard pair.count == 2, !pair[0].isEmpty,
                  !values.contains(where: { $0.0 == String(pair[0]) }) else { return nil }
            let parts = pair[1].split(separator: ":", omittingEmptySubsequences: false)
            guard parts.count == 1 || (f[1] == "view-detail" && parts.count == 3),
                  let value = Double(parts[0]), value.isFinite, (0...1).contains(value) else { return nil }
            let key = String(pair[0])
            if parts.count == 3 {
                guard let low = Int(parts[1]), let high = Int(parts[2]),
                      let range = IntegerControlRange(low: low, high: high) else { return nil }
                ranges[key] = range
            }
            values.append((key, value))
        }
        guard envelope == nil || fm != nil else { return nil }
        return SessionViewState(generation: generation, instance: instance, page: page, bank: bank,
                                width: width, height: height, controls: values,
                                integerRanges: ranges, fm: fm, envelope: envelope)
    }
}

struct SessionViewInfo {
    let generation: UInt64
    let instance: UInt64
    let pages: [String]
    let bankCount: Int
    let actions: [String]

    static func parse(_ line: String) -> SessionViewInfo? {
        let f = line.split(separator: " ")
        guard f.count >= 7, f[0] == "ok", f[1] == "view-info",
              let generation = UInt64(f[2]), let instance = UInt64(f[3]),
              let count = Int(f[4]), (1...16).contains(count),
              let banks = Int(f[5]), banks > 0,
              f.count >= 6 + count, f.count <= 6 + count + 32 else { return nil }
        let pages = f[6..<(6 + count)].map(String.init)
        let actions = f.dropFirst(6 + count).map(String.init)
        guard Set(pages).count == pages.count, Set(actions).count == actions.count else { return nil }
        return SessionViewInfo(generation: generation, instance: instance, pages: pages,
                               bankCount: banks, actions: actions)
    }
}

struct SessionSystem {
    let generation: UInt64
    let width: Int
    let height: Int
    let focus: UInt64?
    let running: Int
    let open: Int
    let instanceLimit: Int
    let programUsage: Int
    let programLimit: Int

    static func parse(_ line: String) -> SessionSystem? {
        let f = line.split(separator: " ")
        guard f.count == 11, f[0] == "ok", f[1] == "system",
              let generation = UInt64(f[2]), let width = Int(f[3]), let height = Int(f[4]),
              (width == 1920 && height == 1080) || (width == 1080 && height == 1920),
              let running = Int(f[6]), let open = Int(f[7]), let limit = Int(f[8]),
              let usage = Int(f[9]), let budget = Int(f[10]),
              running >= 0, running <= open, open <= limit, limit > 0,
              usage >= 0, usage <= budget, budget > 0 else { return nil }
        let focus = UInt64(f[5])
        guard f[5] == "-" || focus != nil else { return nil }
        return SessionSystem(generation: generation, width: width, height: height, focus: focus,
                             running: running, open: open, instanceLimit: limit,
                             programUsage: usage, programLimit: budget)
    }
}

struct SessionVisual {
    let generation: UInt64
    let instance: UInt64
    let theme: String?
    let values: [String: Double]
    let shapes: [ArtShape]

    static func parse(_ line: String) -> SessionVisual? {
        guard line.utf8.count < 65536 else { return nil }
        let sections = line.split(separator: "|", omittingEmptySubsequences: false)
        guard sections.count >= 2, sections.count <= ArtShape.maximum + 2 else { return nil }
        let h = sections[0].split(separator: " ")
        guard h.count == 5, h[0] == "ok", h[1] == "visual",
              let generation = UInt64(h[2]), let instance = UInt64(h[3]),
              h[4] == "-" || CartridgePages.themes.contains(String(h[4])) else { return nil }
        var values: [String: Double] = [:]
        let controls = sections[1].split(separator: " ")
        guard controls.count <= 256 else { return nil }
        for item in controls {
            let pair = item.split(separator: "=", omittingEmptySubsequences: false)
            guard pair.count == 2, !pair[0].isEmpty,
                  let value = Double(pair[1]), (0...1).contains(value),
                  values[String(pair[0])] == nil else { return nil }
            values[String(pair[0])] = value
        }
        guard let shapes = ArtShape.scene(sections.dropFirst(2).joined(separator: "\n"),
                                          keys: Set(values.keys)) else { return nil }
        return SessionVisual(generation: generation, instance: instance,
                             theme: h[4] == "-" ? nil : String(h[4]), values: values, shapes: shapes)
    }
}

struct SessionAudioPatch: Hashable {
    let from: UInt64
    let to: UInt64
}

struct SessionMonitor {
    let direct: Bool
    let hear: String
}

struct SessionAudioPatches {
    let endpoints: [UInt64: Bool]
    let patches: [SessionAudioPatch]
    let monitors: [UInt64: SessionMonitor]

    static func parse(_ line: String) -> SessionAudioPatches? {
        let sections = line.split(separator: "|", omittingEmptySubsequences: false)
        guard sections.count == 2 || sections.count == 3 else { return nil }
        let header = sections[0].split(separator: " ")
        guard header.count >= 2, header.count <= 18,
              header[0] == "ok", header[1] == "audio-patches" else { return nil }
        var endpoints: [UInt64: Bool] = [:]
        for field in header.dropFirst(2) {
            let pair = field.split(separator: ":")
            guard pair.count == 2, let id = UInt64(pair[0]), endpoints[id] == nil,
                  ["0", "1"].contains(pair[1]) else { return nil }
            endpoints[id] = pair[1] == "1"
        }
        let rows = sections[1].split(separator: " ")
        guard rows.count <= 64 else { return nil }
        var patches: [SessionAudioPatch] = []
        for field in rows {
            let pair = field.split(separator: ":")
            guard pair.count == 2, let from = UInt64(pair[0]), let to = UInt64(pair[1]),
                  from != to, endpoints[from] != nil, endpoints[to] == true else { return nil }
            let patch = SessionAudioPatch(from: from, to: to)
            guard !patches.contains(patch) else { return nil }
            patches.append(patch)
        }
        var monitors: [UInt64: SessionMonitor] = [:]
        if sections.count == 3 {
            for row in sections[2].split(separator: " ") {
                let f = row.split(separator: ":")
                guard f.count == 3, let id = UInt64(f[0]), let input = endpoints[id],
                      monitors[id] == nil, ["0", "1"].contains(f[1]),
                      ["processed", "dry", "both"].contains(f[2]),
                      input || f[2] == "processed" else { return nil }
                monitors[id] = SessionMonitor(direct: f[1] == "1", hear: String(f[2]))
            }
            guard monitors.count == endpoints.count else { return nil }
        }
        return SessionAudioPatches(endpoints: endpoints, patches: patches, monitors: monitors)
    }
}

struct ModPort: Hashable {
    let instance: UInt64
    let name: String
    var command: String { "\(instance) \(name)" }
}

struct ModRoute: Hashable {
    let from: ModPort
    let to: ModPort
    let depth: Double
}

struct SessionModulations {
    let sources: [ModPort]
    let targets: [ModPort]
    let routes: [ModRoute]
    let gates: [ModPort]

    static func parse(_ line: String) -> SessionModulations? {
        let sections = line.split(separator: "|", omittingEmptySubsequences: false)
        guard sections.count == 4 else { return nil }
        let header = sections[0].split(separator: " ")
        guard header.count >= 2, header[0] == "ok", header[1] == "mod-patches" else { return nil }
        func port(_ id: Substring, _ name: Substring) -> ModPort? {
            guard let instance = UInt64(id), !name.isEmpty, name.utf8.count <= 64,
                  name.utf8.allSatisfy({ (97...122).contains($0) || (48...57).contains($0) || $0 == 95 })
            else { return nil }
            return ModPort(instance: instance, name: String(name))
        }
        func ports<S: Sequence>(_ rows: S) -> [ModPort]? where S.Element == Substring {
            var values: [ModPort] = []
            for row in rows {
                let p = row.split(separator: ":", omittingEmptySubsequences: false)
                guard p.count == 2, let value = port(p[0], p[1]) else { return nil }
                values.append(value)
            }
            return Set(values).count == values.count ? values : nil
        }
        guard let sources = ports(header.dropFirst(2)),
              let targets = ports(sections[1].split(separator: " ")),
              let gates = ports(sections[3].split(separator: " ")) else { return nil }
        let rows = sections[2].split(separator: " ")
        guard rows.count <= 32 else { return nil }
        var routes: [ModRoute] = []
        for row in rows {
            let p = row.split(separator: ":", omittingEmptySubsequences: false)
            guard p.count == 5, let from = port(p[0], p[1]), let to = port(p[2], p[3]),
                  sources.contains(from), targets.contains(to),
                  let depth = Double(p[4]), (-1...1).contains(depth),
                  !routes.contains(where: { $0.to == to }) else { return nil }
            routes.append(ModRoute(from: from, to: to, depth: depth))
        }
        return SessionModulations(sources: sources, targets: targets, routes: routes, gates: gates)
    }
}

enum SessionProtocol {
    static func performanceRoutes(_ line: String) -> [UInt64: Bool]? {
        let f = line.split(separator: " ")
        guard f.count >= 2, f.count <= 18, f[0] == "ok", f[1] == "performance-routes" else { return nil }
        var result: [UInt64: Bool] = [:]
        for field in f.dropFirst(2) {
            let pair = field.split(separator: ":")
            guard pair.count == 2, let id = UInt64(pair[0]), result[id] == nil,
                  ["0", "1"].contains(pair[1]) else { return nil }
            result[id] = pair[1] == "1"
        }
        return result
    }

    static func telemetry(_ line: String) -> ArtTelemetry? {
        let f = line.split(separator: " ")
        guard f.count == 6, f[0] == "ok", f[1] == "telemetry",
              let frames = UInt64(f[2]), let peak = Double(f[3]), let rms = Double(f[4]),
              (0...1).contains(peak), (0...1).contains(rms),
              let bins = floats(f[5], count: 513),
              bins.allSatisfy({ $0 >= 0 }) else { return nil }
        return ArtTelemetry(peak: peak, rms: rms, spectrum: bins.map(Double.init),
                            milliseconds: Double(frames) / 48)
    }

    static func master(_ line: String) -> Double? {
        let f = line.split(separator: " ")
        guard f.count == 3, f[0] == "ok", f[1] == "master",
              let value = Double(f[2]), (0...1.5).contains(value) else { return nil }
        return value
    }

    static func list(_ line: String) -> (UInt64?, [SessionStrip])? {
        let f = line.split(separator: " ")
        guard f.count >= 3, f.count <= 19, f[0] == "ok", f[1] == "focus" else { return nil }
        let focus = UInt64(f[2])
        guard f[2] == "-" || focus != nil else { return nil }
        var rows: [SessionStrip] = []
        for field in f.dropFirst(3) {
            let p = field.split(separator: ":")
            guard p.count == 8, let id = UInt64(p[0]), !rows.contains(where: { $0.id == id }),
                  ["0", "1"].contains(p[3]), ["0", "1"].contains(p[5]), ["0", "1"].contains(p[6]),
                  let level = Double(p[4]), (0...1.5).contains(level),
                  let peak = Double(p[7]), peak.isFinite, peak >= 0 else { return nil }
            rows.append(SessionStrip(id: id, package: String(p[1]), release: String(p[2]), running: p[3] == "1",
                                     level: level, mute: p[5] == "1", solo: p[6] == "1", peak: peak))
        }
        if let focus, !rows.contains(where: { $0.id == focus }) { return nil }
        return (focus, rows)
    }

    static func pcm(_ line: String) -> [Float]? {
        let f = line.split(separator: " ")
        guard f.count == 5, f[0] == "ok", f[1] == "pcm1", f[2] == "48000", f[3] == "128",
              let samples = floats(f[4], count: 256),
              samples.allSatisfy({ abs($0) <= 1 }) else { return nil }
        return samples
    }

    private static func floats(_ hex: Substring, count: Int) -> [Float]? {
        guard hex.utf8.count == count * 8 else { return nil }
        let bytes = Array(hex.utf8)
        func digit(_ b: UInt8) -> UInt32? {
            if (48...57).contains(b) { return UInt32(b - 48) }
            if (97...102).contains(b) { return UInt32(b - 87) }
            if (65...70).contains(b) { return UInt32(b - 55) }
            return nil
        }
        var samples: [Float] = []
        samples.reserveCapacity(count)
        for offset in stride(from: 0, to: bytes.count, by: 8) {
            var bits: UInt32 = 0
            for i in 0..<4 {
                guard let hi = digit(bytes[offset + i * 2]), let lo = digit(bytes[offset + i * 2 + 1]) else { return nil }
                bits |= (hi * 16 + lo) << (i * 8)
            }
            let sample = Float(bitPattern: bits)
            guard sample.isFinite else { return nil }
            samples.append(sample)
        }
        return samples
    }
}


/// Host render timings, not hardware callback or playback underrun counts.
struct SessionTiming {
    let blocks: UInt64
    let misses: UInt64
    let p99: UInt64

    static func parse(_ line: String) -> SessionTiming? {
        let f = line.split(separator: " ")
        guard f.count == 9, f[0] == "ok", f[1] == "audio-timing" else { return nil }
        let v = f.dropFirst(2).compactMap { UInt64($0) }
        guard v.count == 7, v[1] <= v[0], v[2] <= v[5],
              v[3] <= v[4], v[4] <= v[5], v[6] > 0 else { return nil }
        return SessionTiming(blocks: v[0], misses: v[1], p99: v[4])
    }
}

struct SessionDevice {
    let hand: UInt16?
    let slots: [UInt32?]

    static func parse(_ line: String) -> SessionDevice? {
        let f = line.split(separator: " ")
        guard f.count == 7, f[0] == "ok", f[1] == "device" else { return nil }
        let hand = UInt16(f[2])
        guard f[2] == "-" || (hand != nil && hand != 0) else { return nil }
        var slots: [UInt32?] = []
        for field in f.dropFirst(3) {
            let id = UInt32(field)
            guard field == "-" || (id != nil && id != 0) else { return nil }
            slots.append(id)
        }
        return SessionDevice(hand: hand, slots: slots)
    }
}

struct SessionResources {
    let ram: UInt64
    let ramLimit: UInt64
    let gpu: UInt64
    let gpuLimit: UInt64

    static func parse(_ line: String) -> SessionResources? {
        let f = line.split(separator: " ")
        guard f.count == 8, f[0] == "ok", f[1] == "resource-detail" else { return nil }
        let v = f.dropFirst(2).compactMap { UInt64($0) }
        guard v.count == 6, v[1] > 0, v[3] > 0, v[5] > 0,
              v[0] <= v[1], v[2] <= v[3], v[2] <= v[0], v[4] <= v[5] else { return nil }
        return SessionResources(ram: v[0], ramLimit: v[1], gpu: v[2], gpuLimit: v[3])
    }
}


struct SessionHandRoute: Hashable {
    let target: ModPort
    let depth: Double
}

struct SessionSlotRoute: Hashable {
    let slot: Int
    let target: ModPort
}

struct SessionPeripheralRoutes {
    let hand: [SessionHandRoute]
    let slots: [SessionSlotRoute]

    static func parse(_ line: String) -> SessionPeripheralRoutes? {
        let sections = line.split(separator: "|", omittingEmptySubsequences: false)
        guard sections.count == 2 else { return nil }
        let header = sections[0].split(separator: " ")
        guard header.count >= 2, header[0] == "ok", header[1] == "device-routes" else { return nil }
        func port(_ id: Substring, _ name: Substring) -> ModPort? {
            guard let instance = UInt64(id), !name.isEmpty, name.utf8.count <= 64,
                  name.utf8.allSatisfy({ (97...122).contains($0) || (48...57).contains($0) || $0 == 95 })
            else { return nil }
            return ModPort(instance: instance, name: String(name))
        }
        let handRows = header.dropFirst(2)
        let slotRows = sections[1].split(separator: " ")
        guard handRows.count <= 32, slotRows.count <= 32 else { return nil }
        var hand: [SessionHandRoute] = []
        var slots: [SessionSlotRoute] = []
        for row in handRows {
            let p = row.split(separator: ":", omittingEmptySubsequences: false)
            guard p.count == 3, let target = port(p[0], p[1]),
                  let depth = Double(p[2]), (-1...1).contains(depth),
                  !hand.contains(where: { $0.target == target }) else { return nil }
            hand.append(SessionHandRoute(target: target, depth: depth))
        }
        for row in slotRows {
            let p = row.split(separator: ":", omittingEmptySubsequences: false)
            guard p.count == 3, let slot = Int(p[0]), (0..<4).contains(slot),
                  let target = port(p[1], p[2]),
                  !slots.contains(where: { $0.target == target }) else { return nil }
            slots.append(SessionSlotRoute(slot: slot, target: target))
        }
        return SessionPeripheralRoutes(hand: hand, slots: slots)
    }
}
