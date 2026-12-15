import Foundation

struct AuthorParameter: Identifiable {
    let id: String
    let label: String
    let live: Bool
    let initial: Double
}

struct AuthorEngine: Identifiable {
    let id: String
    let version: String
    let title: String
    var parameters: [AuthorParameter] = []

    static func parse(_ rows: [[String]]) -> [AuthorEngine]? {
        var engines: [AuthorEngine] = []
        for row in rows {
            switch row.first {
            case "engine":
                guard row.count == 4, !engines.contains(where: { $0.id == row[1] }) else { return nil }
                engines.append(AuthorEngine(id: row[1], version: row[2], title: row[3]))
            case "parameter":
                guard row.count == 9, let index = engines.firstIndex(where: { $0.id == row[1] }),
                      !engines[index].parameters.contains(where: { $0.id == row[2] }),
                      ["Live", "Prepare"].contains(row[4]), let value = Double(row[5]),
                      value.isFinite, (0...1).contains(value) else { return nil }
                engines[index].parameters.append(AuthorParameter(id: row[2], label: row[3],
                    live: row[4] == "Live", initial: value))
            default: return nil
            }
        }
        return engines.isEmpty ? nil : engines
    }
}

struct AuthorPage: Identifiable {
    let id: String
    var title: String
}

enum AuthorOperation: String, CaseIterable, Identifiable {
    case set, add, scale
    var id: String { rawValue }
    var range: ClosedRange<Double> {
        switch self {
        case .set: return 0...1
        case .add: return -1...1
        case .scale: return 0...2
        }
    }
}

struct AuthorStep: Identifiable {
    let id = UUID()
    var operation = AuthorOperation.set
    var control: String
    var value = 0.5
}

struct AuthorAction: Identifiable {
    let id: String
    var title: String
    var steps: [AuthorStep]
}

struct AuthorDraft {
    var id = "new_cartridge"
    var title = "New Cartridge"
    var release = 1
    var icon = "synth"
    private(set) var engine: AuthorEngine
    var values: [String: Double] = [:]
    var pages: [AuthorPage] = []
    var assignments: [String: String] = [:]
    var actions: [AuthorAction] = []
    var theme: String?
    var widgets: [String: String] = [:]
    var order: [String] = []
    var artworkText = ""
    var programText = ""
    var bankText = ""
    private var nextPage = 1
    private var nextAction = 1

    init(engine: AuthorEngine) {
        self.engine = engine
        select(engine)
    }

    mutating func select(_ engine: AuthorEngine) {
        self.engine = engine
        values = Dictionary(uniqueKeysWithValues: engine.parameters.map { ($0.id, $0.initial) })
        pages = [AuthorPage(id: "main", title: "Main")]
        assignments = Dictionary(uniqueKeysWithValues: engine.parameters.map { ($0.id, "main") })
        actions = []
        theme = nil
        widgets = [:]
        artworkText = ""
        bankText = ""
        programText = engine.id == "program_stereo" ? "ROVE-DSP 1\ncopy 0 0\nout 0 1" : ""
        order = engine.parameters.map(\.id)
        nextPage = 1
        nextAction = 1
        switch engine.id {
        case "adsr": icon = "envelope"
        case "stereo_delay", "program_stereo": icon = "delay"
        case "stereo_reverb": icon = "reverb"
        default: icon = "synth"
        }
    }

    mutating func addPage() {
        guard pages.count < 16 else { return }
        while pages.contains(where: { $0.id == "page_\(nextPage)" }) { nextPage += 1 }
        pages.append(AuthorPage(id: "page_\(nextPage)", title: "Page \(nextPage + 1)"))
        nextPage += 1
    }

    mutating func removePage(_ id: String) {
        guard pages.count > 1, let fallback = pages.first(where: { $0.id != id })?.id else { return }
        pages.removeAll { $0.id == id }
        for key in Array(assignments.keys) where assignments[key] == id { assignments[key] = fallback }
    }

    mutating func addAction() {
        guard actions.count < 32, let first = engine.parameters.first(where: { $0.live }) else { return }
        while actions.contains(where: { $0.id == "action_\(nextAction)" }) { nextAction += 1 }
        actions.append(AuthorAction(id: "action_\(nextAction)", title: "Action \(nextAction)",
                                    steps: [AuthorStep(control: first.id)]))
        nextAction += 1
    }

    private static func validID(_ value: String) -> Bool {
        let bytes = Array(value.utf8)
        return (1...64).contains(bytes.count) && (97...122).contains(bytes[0])
            && bytes.dropFirst().allSatisfy { (97...122).contains($0) || (48...57).contains($0) || $0 == 95 }
    }

    private static func validTitle(_ value: String) -> Bool {
        !value.isEmpty && value.utf8.count <= 80 && value == value.trimmingCharacters(in: .whitespacesAndNewlines)
            && !value.unicodeScalars.contains { CharacterSet.controlCharacters.contains($0) }
    }

    func source() -> String? {
        guard Self.validID(id), Self.validTitle(title), (1...Int(UInt32.max)).contains(release),
              ["synth", "envelope", "delay", "reverb"].contains(icon),
              (1...16).contains(pages.count), actions.count <= 32 else { return nil }
        var lines = ["ROVE-AUTHOR 1", "id \(id)", "release \(release)", "title \(title)",
                     "icon \(icon)", "engine \(engine.id)"]
        for p in engine.parameters {
            guard let value = values[p.id], value.isFinite, (0...1).contains(value) else { return nil }
            lines.append("default \(p.id)=\(value)")
        }
        if engine.id == "program_stereo" {
            guard programText.utf8.count <= 8192 else { return nil }
            var code = programText.components(separatedBy: "\n")
            if code.last == "" { code.removeLast() }
            guard (3...66).contains(code.count), code.first == "ROVE-DSP 1",
                  code.last?.hasPrefix("out ") == true,
                  !code.contains(where: { $0 == "ui" || $0 == "dsp" || $0.isEmpty }) else { return nil }
            lines += ["dsp"] + code
        } else if !programText.isEmpty { return nil }
        if !bankText.isEmpty {
            guard programText.isEmpty, let bank = AuthorAsset.decode(bankText, engine: engine.id) else { return nil }
            lines += ["bank", bank.header, bank.hex]
        }
        let validKeys = Set(engine.parameters.map(\.id))
        guard Set(order) == validKeys, order.count == validKeys.count,
              Set(pages.map(\.id)).count == pages.count,
              Set(actions.map(\.id)).count == actions.count,
              widgets.allSatisfy({ validKeys.contains($0.key) && ["slider", "knob"].contains($0.value) }),
              theme == nil || ["mint", "amber", "ice", "magenta", "mono"].contains(theme ?? "") else { return nil }
        guard let artwork = ArtShape.scene(artworkText, keys: validKeys) else { return nil }
        let visualVersion: Int
        if artwork.contains(where: { $0.kind == .bitmap }) { visualVersion = 6 }
        else if artwork.contains(where: { $0.kind == .pulse }) { visualVersion = 5 }
        else if artwork.contains(where: { $0.kind == .meter }) { visualVersion = 4 }
        else if !artwork.isEmpty { visualVersion = 3 }
        else { visualVersion = theme != nil || !widgets.isEmpty ? 2 : 1 }
        lines += ["ui", "ROVE-UI \(visualVersion)"]
        lines += artwork.map { "art " + $0.source }
        if let theme { lines.append("theme " + theme) }
        for key in widgets.keys.sorted() {
            if let widget = widgets[key] { lines.append("widget \(key) \(widget)") }
        }
        for page in pages {
            let members = order.filter { assignments[$0] == page.id }
            guard Self.validID(page.id), Self.validTitle(page.title), !members.isEmpty else { return nil }
            lines.append("page \(page.id) \(page.title)")
            lines += members.map { "control \($0)" }
            lines.append("end")
        }
        guard engine.parameters.allSatisfy({ p in pages.contains { $0.id == assignments[p.id] } }) else { return nil }
        for action in actions {
            guard Self.validID(action.id), Self.validTitle(action.title), (1...16).contains(action.steps.count) else { return nil }
            lines.append("action \(action.id) \(action.title)")
            for step in action.steps {
                guard engine.parameters.contains(where: { $0.live && $0.id == step.control }),
                      step.value.isFinite, step.operation.range.contains(step.value) else { return nil }
                lines.append("\(step.operation.rawValue) \(step.control) \(step.value)")
            }
            lines.append("end")
        }
        lines.append("end-ui")
        let result = lines.joined(separator: "\n") + "\n"
        return result.utf8.count <= 65536 ? result : nil
    }
}

struct AuthorAsset {
    let header: String
    var bytes: [UInt8]

    static func headers(_ engine: String) -> [String] {
        switch engine {
        case "plaits_wavetable": return ["ROVE-WAVETABLE 1"]
        case "plaits_terrain": return ["ROVE-TERRAIN 1"]
        case "plaits_speech": return ["ROVE-LPC-WORD 1", "ROVE-LPC-PHRASE 1"]
        case "plaits_six_bass", "plaits_six_keys", "plaits_six_texture": return ["ROVE-FM-BANK 1"]
        default: return []
        }
    }

    static func decode(_ text: String, engine: String) -> AuthorAsset? {
        guard text.utf8.count <= 16416 else { return nil }
        var lines = text.components(separatedBy: "\n")
        if lines.last == "" { lines.removeLast() }
        guard lines.count == 2, headers(engine).contains(lines[0]) else { return nil }
        let hex = Array(lines[1].utf8)
        guard !hex.isEmpty, hex.count.isMultiple(of: 2) else { return nil }
        let count = hex.count / 2
        switch lines[0] {
        case "ROVE-WAVETABLE 1": guard count == 8192 else { return nil }
        case "ROVE-TERRAIN 1": guard count == 4096 else { return nil }
        case "ROVE-FM-BANK 1": guard count == 4104 else { return nil }
        default: guard count <= 2048 else { return nil }
        }
        func nibble(_ byte: UInt8) -> UInt8? {
            switch byte {
            case 48...57: return byte - 48
            case 65...70: return byte - 55
            case 97...102: return byte - 87
            default: return nil
            }
        }
        var data: [UInt8] = []
        data.reserveCapacity(count)
        for i in stride(from: 0, to: hex.count, by: 2) {
            guard let a = nibble(hex[i]), let b = nibble(hex[i + 1]) else { return nil }
            data.append(a * 16 + b)
        }
        return AuthorAsset(header: lines[0], bytes: data)
    }

    var hex: String {
        let digits = Array("0123456789abcdef".utf8)
        var result: [UInt8] = []
        result.reserveCapacity(bytes.count * 2)
        for byte in bytes {
            result.append(digits[Int(byte >> 4)])
            result.append(digits[Int(byte & 15)])
        }
        return String(decoding: result, as: UTF8.self)
    }

    var text: String { header + "\n" + hex + "\n" }
}
