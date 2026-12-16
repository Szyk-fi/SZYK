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
        let resource = ["resources", "1", "1024", "512", "0", "0", "1", "1", "0", "0", "1", "0"]
        let parsed = LibraryResources.parse([resource])!
        precondition(parsed.reservedBytes == 1024 && parsed.knownNativeBytes == 512)
        precondition(parsed.noteInput && parsed.audioOutput && !parsed.audioInput)
        var bad = resource
        bad[3] = "2048"
        precondition(LibraryResources.parse([bad]) == nil)
        bad = resource
        bad[4] = "257"
        precondition(LibraryResources.parse([bad]) == nil)
        bad = resource
        bad[1] = "2"
        precondition(LibraryResources.parse([bad]) == nil)
        precondition(LibraryResources.parse([resource, resource]) == nil)
        try isolatedInspection(release)
        print("Library preview identity, descriptor, artwork, render validation and copied-release worker checks passed")
    }

    static func isolatedInspection(_ release: LibraryRelease) throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("rove-preview-test-" + UUID().uuidString)
        try fm.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: root) }
        let store = root.appendingPathComponent("cartridges")
        try fm.createDirectory(at: store, withIntermediateDirectories: false)
        let package = store.appendingPathComponent(release.filename)
        let original = Data("immutable fixture".utf8)
        try original.write(to: package)
        let executable = root.appendingPathComponent("runtime")
        // A protocol fixture, not a DSP runtime. It mutates the staged copy
        // deliberately so this regression detects accidental use of the live store.
        let script = """
        #!/bin/sh
        set -eu
        test "$1" = preview
        test "$3" = "$HOME/cartridges"
        test "$4" = rove_test
        test "$5" = 2
        test -f "$3/rove_test-2.roveapp"
        test -d "$ROVE_MEDIA_STORE"
        if [ "$2" = describe ]; then
            printf 'domain\\taudio\\ncontrol\\tgain\\tGain\\tlinear\\t0.5\\t0.5\\t0\\t1\\tLinear\\n'
            printf 'changed staging only' > "$3/rove_test-2.roveapp"
        elif [ "$2" = load-preset ]; then
            test "$6" = "$HOME/selected.rovepreset"
            test "$(cat "$6")" = 'preset fixture'
            printf 'changed private preset only' > "$6"
            printf 'domain\\taudio\\ncontrol\\tgain\\tGain\\tlinear\\t0.25\\t0.25\\t0\\t1\\tLinear\\n'
        elif [ "$2" = render ]; then
            test "$6" = 60
            test "$7" = "$HOME/audition.wav"
            test "$8" = gain=0.25
            dd if=/dev/zero of="$7" bs=44 count=1 2>/dev/null
            printf 'result\\taudio\\t0.25\\t0.1\\n'
            i=0
            while [ "$i" -lt 250 ]; do
                printf 'point\\t-0.1\\t0.2\\n'
                i=$((i + 1))
            done
        elif [ "$2" = ui ]; then
            printf 'theme\\tmint\\npage\\tmain\\tMain\\nmember\\tmain\\tgain\\n'
        elif [ "$2" = resources ]; then
            printf 'resources\\t1\\t1024\\t512\\t0\\t0\\t1\\t1\\t0\\t0\\t1\\t0\\n'
        else
            exit 1
        fi
        """
        try Data(script.utf8).write(to: executable)
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: executable.path)
        let result = try LibraryPreviewWorker.inspect(runtime: executable.path, store: store.path, release: release)
        precondition(result.labels["gain"] == "Gain")
        precondition(result.resources?.reservedBytes == 1024)
        let preset = root.appendingPathComponent("saved.rovepreset")
        let bytes = Data("preset fixture".utf8)
        try bytes.write(to: preset)
        let snapshot = try LibraryPreviewWorker.snapshotPreset(preset)
        precondition(snapshot == bytes)
        let saved = try LibraryPreviewWorker.inspect(runtime: executable.path, store: store.path,
                                                     release: release, preset: snapshot)
        precondition(saved.values["gain"] == 0.25)
        let rendered = try LibraryPreviewWorker.render(runtime: executable.path, store: store.path,
                                                       release: release, note: 60, preset: snapshot)
        precondition(rendered.points.count == 250 && rendered.audio?.count == 44)
        precondition(rendered.peak == 0.25)
        let unchanged = try Data(contentsOf: preset)
        precondition(unchanged == bytes)
        try fm.removeItem(at: preset)
        try fm.createSymbolicLink(at: preset, withDestinationURL: executable)
        do {
            _ = try LibraryPreviewWorker.snapshotPreset(preset)
            preconditionFailure("Preset symbolic link accepted")
        } catch { }
        let remaining = try Data(contentsOf: package)
        precondition(remaining == original)
        try fm.removeItem(at: package)
        try fm.createSymbolicLink(at: package, withDestinationURL: executable)
        do {
            _ = try LibraryPreviewWorker.inspect(runtime: executable.path, store: store.path, release: release)
            preconditionFailure("Symbolic link accepted")
        } catch { }
    }
}
