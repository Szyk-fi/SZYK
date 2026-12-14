import Foundation

struct RackPort: Equatable {
    let name: String
    let kind: String
}

struct RackPackage: Identifiable {
    let id: String
    let package: String
    let release: String
    let title: String
    let audioOut: Bool
    let audioIn: Bool
    var inputs: [RackPort] = []
    var outputs: [RackPort] = []
    var targets: [String] = []

    static func parse(_ rows: [[String]]) -> [RackPackage]? {
        var result: [RackPackage] = []
        for row in rows {
            guard let kind = row.first, row.count >= 3 else { return nil }
            let id = row[1] + "@" + row[2]
            switch kind {
            case "package":
                guard row.count == 6, !result.contains(where: { $0.id == id }),
                      ["0", "1"].contains(row[4]), ["0", "1"].contains(row[5]) else { return nil }
                result.append(RackPackage(id: id, package: row[1], release: row[2], title: row[3],
                                          audioOut: row[4] == "1", audioIn: row[5] == "1"))
            case "port":
                guard row.count == 6, let index = result.firstIndex(where: { $0.id == id }),
                      ["Cv", "Gate", "Trigger"].contains(row[5]) else { return nil }
                let port = RackPort(name: row[4], kind: row[5])
                if row[3] == "in" { result[index].inputs.append(port) }
                else if row[3] == "out" { result[index].outputs.append(port) }
                else { return nil }
            case "mod-target":
                guard row.count == 4, let index = result.firstIndex(where: { $0.id == id }) else { return nil }
                result[index].targets.append(row[3])
            default: return nil
            }
        }
        return result
    }
}

struct DraftModule: Identifiable {
    let id: Int
    let package: RackPackage
    var label: String { "\(id) · \(package.title)" }
}

enum RouteKind: String, CaseIterable, Identifiable {
    case audio = "audio"
    case cv = "cv"
    case modulation = "mod"
    var id: String { rawValue }
}

struct DraftRoute: Identifiable, Equatable {
    let id: UUID
    let kind: RouteKind
    let from: Int
    let to: Int
    let source: String
    let target: String
    let depth: Double
    let delayed: Bool

    var label: String {
        switch kind {
        case .audio: return "\(from) → \(to)" + (delayed ? " · z⁻¹" : "")
        case .cv: return "\(from).\(source) → \(to).\(target)" + (delayed ? " · z⁻¹" : "")
        case .modulation: return "\(from).\(source) → \(to).\(target) × \(String(format: "%.2f", depth))"
        }
    }
}

struct RackDraft {
    private(set) var modules: [DraftModule] = []
    private(set) var routes: [DraftRoute] = []
    private(set) var next = 0
    var output: Int?

    mutating func add(_ package: RackPackage) -> Bool {
        guard modules.count < 16, next < Int.max else { return false }
        let id = next
        next += 1
        modules.append(DraftModule(id: id, package: package))
        if output == nil && package.audioOut { output = id }
        return true
    }

    mutating func remove(_ id: Int) {
        modules.removeAll { $0.id == id }
        routes.removeAll { $0.from == id || $0.to == id }
        if output == id { output = nil }
    }

    mutating func disconnect(_ id: UUID) { routes.removeAll { $0.id == id } }

    mutating func connect(kind: RouteKind, from: Int, to: Int, source: String,
                          target: String, depth: Double, delayed: Bool) -> Bool {
        guard let a = modules.first(where: { $0.id == from })?.package,
              let b = modules.first(where: { $0.id == to })?.package,
              depth.isFinite, (-1...1).contains(depth) else { return false }
        switch kind {
        case .audio:
            guard a.audioOut && b.audioIn else { return false }
            guard !routes.contains(where: { $0.kind == .audio && $0.from == from && $0.to == to }) else { return false }
        case .cv:
            guard let port = a.outputs.first(where: { $0.name == source }),
                  b.inputs.contains(where: { $0.name == target && $0.kind == port.kind }),
                  !routes.contains(where: { $0.kind == .cv && $0.to == to && $0.target == target }) else { return false }
        case .modulation:
            guard a.outputs.contains(where: { $0.name == source && $0.kind == "Cv" }),
                  b.targets.contains(target),
                  !routes.contains(where: { $0.kind == .modulation && $0.from == from && $0.to == to && $0.source == source && $0.target == target }) else { return false }
        }
        // Audio and CV domains have separate directed dependency graphs.
        if kind != .modulation && !delayed {
            var pending = [to]
            var visited = Set<Int>()
            while let node = pending.popLast() {
                if node == from { return false }
                if visited.insert(node).inserted {
                    pending += routes.filter { $0.kind == kind && !$0.delayed && $0.from == node }.map(\.to)
                }
            }
        }
        routes.append(DraftRoute(id: UUID(), kind: kind, from: from, to: to, source: source,
                                 target: target, depth: depth, delayed: kind != .modulation && delayed))
        return true
    }

    // Draft IDs are stable while editing. A new file receives contiguous IDs
    // in the actual creation order, including correct remapping after removal.
    func operations() -> [String]? {
        guard let output, modules.contains(where: { $0.id == output && $0.package.audioOut }) else { return nil }
        let ids = Dictionary(uniqueKeysWithValues: modules.enumerated().map { ($0.element.id, $0.offset) })
        var ops = modules.map { "add:\($0.package.package):\($0.package.release)" }
        for r in routes {
            guard let from = ids[r.from], let to = ids[r.to] else { return nil }
            let delay = r.delayed ? 1 : 0
            switch r.kind {
            case .audio: ops.append("audio:\(from):\(to):\(delay)")
            case .cv: ops.append("cv:\(from):\(r.source):\(to):\(r.target):\(delay)")
            case .modulation: ops.append("mod:\(from):\(r.source):\(to):\(r.target):\(r.depth)")
            }
        }
        guard let sink = ids[output] else { return nil }
        ops.append("out:\(sink)")
        return ops
    }
}
