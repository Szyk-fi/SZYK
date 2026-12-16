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
        print("Library index: 240 endpoints, exact identities, global search, category and fallback checks passed")
    }
}
