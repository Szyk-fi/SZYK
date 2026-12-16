import Foundation

@main
struct LibraryIndexTests {
    static func main() {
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
        print("Library index: 240 endpoints, exact identity, preview, bounded favorites and recents passed")
    }
}
