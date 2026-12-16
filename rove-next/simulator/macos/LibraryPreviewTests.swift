import Foundation

@main
struct LibraryPreviewTests {
    static func main() throws {
        let release = LibraryRelease("cartridge:rove_test@2")!
        precondition(release.filename == "rove_test-2.roveapp")
        for key in ["cartridge:../other@1", "cartridge:a@0", "cartridge:a@01",
                    "cartridge:a@4294967296", "cartridge:A@1", "cartridge:a@1@2",
                    "engine:a@1", "cartridge:a/b@1"] {
            precondition(LibraryRelease(key) == nil)
        }
        let rows = [["domain", "audio"],
                    ["control", "gain", "Gain", "linear", "0.5", "0.5", "0", "1", "Linear"]]
        let ui = [["theme", "mint"], ["page", "main", "Main"],
                  ["member", "main", "gain"], ["art", "bar 0 0 1000 1000 ffffff gain"]]
        let inspection = LibraryInspection.parse(descriptor: rows, ui: ui)!
        precondition(inspection.values["gain"] == 0.5)
        precondition(inspection.layout.artwork.count == 1)
        precondition(LibraryInspection.parse(descriptor: rows + [rows[1]], ui: ui) == nil)
        precondition(LibraryInspection.parse(descriptor: rows, ui: ui + [["member", "main", "missing"]]) == nil)
        var invalid = rows
        invalid[1][5] = "nan"
        precondition(LibraryInspection.parse(descriptor: invalid, ui: []) == nil)
        let points = Array(repeating: ["point", "-0.1", "0.2"], count: 250)
        let audio = [["result", "audio", "0.2", "0.1"]] + points
        precondition(LibraryRender.parse(audio, audio: Data([1]))?.points.count == 250)
        precondition(LibraryRender.parse(audio, audio: nil) == nil)
        precondition(LibraryRender.parse(Array(audio.dropLast()), audio: Data([1])) == nil)
        let cv = [["result", "cv", "0", "0"]] + points
        precondition(LibraryRender.parse(cv, audio: Data([1]))?.audio == nil)
        print("Library preview identity, descriptor, artwork and render validation passed")
    }
}
