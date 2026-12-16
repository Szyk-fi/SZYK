import Foundation

@main
struct LibraryIndexTests {
    static func main() throws {
        let categories = ["cutoff", "attack", "pitch", "waveform", "rate", "density", "gain", "feedback", "phase", "unknown"]
        let choices = (0..<24).flatMap { instance in
            categories.map { key in
                LibraryChoice(value: "\(instance):\(key)", title: key,
                              path: ["Instruments", "Synth #\(instance)", LibraryIndex.parameter(key)],
                              detail: "\(instance) / \(key)")
            }
        }
        precondition(choices.count == 240)
        precondition(Set(choices.map(\.value)).count == 240)
        precondition(LibraryIndex.branches(choices, path: []) == ["Instruments"])
        precondition(LibraryIndex.branches(choices, path: ["Instruments"]).count == 24)
        let path = ["Instruments", "Synth #5", "Filters"]
        let visible = LibraryIndex.visible(choices, path: path, query: "")
        precondition(visible.map(\.value) == ["5:cutoff"])
        let search = LibraryIndex.visible(choices, path: ["Nonexistent"], query: "SYNTH #5 cutoff")
        precondition(search.map(\.value) == ["5:cutoff"])
        precondition(LibraryIndex.visible(choices, path: [], query: "cutoff").count == 24)
        precondition(LibraryIndex.visible(choices, path: [], query: "does not exist").isEmpty)
        precondition(LibraryIndex.visible(choices, path: [], query: "   ").count == 240)
        precondition(LibraryIndex.parameter("op2_level") == "FM operators")
        precondition(LibraryIndex.parameter("future_custom_control") == "Other controls")
        precondition(LibraryIndex.engine("plaits_fm") == ["Instruments", "FM"])
        precondition(LibraryIndex.engine("future_engine") == ["Other", "Unclassified"])
        let releases = [
            LibraryChoice(value: "a@1", title: "Synth", path: ["Instruments"], detail: "v1"),
            LibraryChoice(value: "a@2", title: "Synth", path: ["Instruments"], detail: "v2"),
        ]
        precondition(LibraryIndex.visible(releases, path: [], query: "Synth").map(\.value) == ["a@1", "a@2"])
        let preview = LibraryPreview.cartridge(engine: "cloud_grains", symbol: "waveform", release: "2")
        precondition(preview.summary.contains("granular"))
        precondition(preview.action == "Load")
        precondition(preview.facts.contains("Release 2"))
        let favorite = LibraryChoice(value: "a@1", title: "Synth", path: ["Instruments"],
                                     historyKey: "cartridge:a@1", preview: preview)
        let updated = LibraryChoice(value: "a@2", title: "Synth", path: ["Instruments"],
                                    historyKey: "cartridge:a@2")
        var history = LibraryHistory()
        history.toggle("cartridge:a@1")
        history.record("cartridge:a@1")
        history.record("cartridge:a@2")
        history.record("cartridge:a@1")
        precondition(history.available([favorite, updated], recent: true).map(\.value) == ["a@1", "a@2"])
        precondition(history.available([updated], recent: false).isEmpty)
        precondition(LibraryIndex.matches(favorite, query: "granular"))
        history.toggle("cartridge:a@1")
        precondition(history.favorites.isEmpty)
        for n in 0..<1000 {
            history.record("engine:\(n)")
            history.toggle("engine:\(n)")
        }
        precondition(history.recents.count == LibraryHistory.recentLimit)
        precondition(history.favorites.count == LibraryHistory.favoriteLimit)
        let data = try! JSONEncoder().encode(history)
        precondition(LibraryHistory.decode(data).recents == history.recents)
        precondition(LibraryHistory.decode(Data("invalid".utf8)).favorites.isEmpty)
        precondition(LibraryIndex.parameter("level6") == "Levels & output")
        precondition(LibraryHistory.location(store: "/tmp/lab/cartridges")?.path == "/tmp/lab/library-history.json")
        try presetDiscovery()
        print("Library index: 240 endpoints, exact identity, preview, bounded history and preset discovery passed")
    }

    static func presetDiscovery() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("rove-preset-test-" + UUID().uuidString)
        let bass = root.appendingPathComponent("Bass")
        try fm.createDirectory(at: bass, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }
        let header = "ROVE-CARTRIDGE-PRESET 1\nid rove_test\nrelease 2\n"
        let valid = Data((header + "ROVE-PRESET 1\n").utf8)
        try valid.write(to: bass.appendingPathComponent("Warm.rovepreset"))
        try valid.write(to: root.appendingPathComponent("Dry.rovepreset"))
        try Data((header.replacingOccurrences(of: "release 2", with: "release 1") + "body").utf8)
            .write(to: root.appendingPathComponent("Old.rovepreset"))
        try Data((header.replacingOccurrences(of: "rove_test", with: "other") + "body").utf8)
            .write(to: root.appendingPathComponent("Other.rovepreset"))
        try valid.write(to: root.appendingPathComponent("Wrong.txt"))
        try fm.createSymbolicLink(at: root.appendingPathComponent("Link.rovepreset"),
                                  withDestinationURL: bass.appendingPathComponent("Warm.rovepreset"))
        let warm = bass.appendingPathComponent("Warm.rovepreset")
        let dry = root.appendingPathComponent("Dry.rovepreset")
        let sidecar = warm.appendingPathExtension("tags.json")
        let tagData = Data(#"{"version":1,"id":"rove_test","release":"2","tags":[" Ambient ","dark","AMBIENT","Béll","bell"]}"#.utf8)
        try tagData.write(to: sidecar)
        try fm.createSymbolicLink(at: dry.appendingPathExtension("tags.json"),
                                  withDestinationURL: sidecar)
        precondition(LibraryPresets.tags(for: warm, id: "rove_test", release: "2") == ["Ambient", "dark", "Béll"])
        precondition(LibraryPresets.tags(for: warm, id: "rove_test", release: "1").isEmpty)
        precondition(LibraryPresets.tags(for: dry, id: "rove_test", release: "2").isEmpty)
        let choices = try LibraryPresets.choices(directory: root, id: "rove_test", release: "2")
        precondition(Set(choices.map(\.title)) == ["Warm", "Dry"])
        precondition(choices.first { $0.title == "Warm" }?.path == ["Saved sounds", "Bass"])
        precondition(choices.allSatisfy { $0.historyKey == nil && $0.preview?.action == "Load preset" })
        precondition(choices.allSatisfy { $0.presetSource?.releaseKey == "cartridge:rove_test@2" && $0.presetSource?.url == $0.value })
        precondition(!LibraryPresets.compatible(Data(header.utf8), id: "rove_test", release: "2"))
        precondition(!LibraryPresets.compatible(valid, id: "rove_test", release: "1"))
        precondition(LibraryIndex.visible(choices, path: [], query: "ambient DARK").map(\.title) == ["Warm"])
        precondition(choices.first { $0.title == "Warm" }?.preview?.facts.contains("Tags: Ambient, dark, Béll") == true)
        for invalid in [
            Data("not json".utf8),
            Data(#"{"version":2,"id":"rove_test","release":"2","tags":["dark"]}"#.utf8),
            Data(#"{"version":1,"id":"other","release":"2","tags":["dark"]}"#.utf8),
            Data(#"{"version":1,"id":"rove_test","release":"2","tags":[""]}"#.utf8),
            Data(#"{"version":1,"id":"rove_test","release":"2","tags":["a\nb"]}"#.utf8),
            Data(repeating: 65, count: 4097),
            try JSONSerialization.data(withJSONObject: ["version": 1, "id": "rove_test", "release": "2",
                                                        "tags": Array(repeating: "dark", count: 13)]),
            try JSONSerialization.data(withJSONObject: ["version": 1, "id": "rove_test", "release": "2",
                                                        "tags": [String(repeating: "x", count: 65)]])
        ] {
            try invalid.write(to: sidecar)
            precondition(LibraryPresets.tags(for: warm, id: "rove_test", release: "2").isEmpty)
        }
        let untagged = try LibraryPresets.choices(directory: root, id: "rove_test", release: "2")
        precondition(Set(untagged.map(\.title)) == ["Warm", "Dry"])
        precondition(LibraryIndex.visible(untagged, path: [], query: "ambient").isEmpty)
    }
}
