import Foundation

/// A version-pinned identity from the library catalog, never a path supplied
/// by a cartridge. Match the runtime's valid_id and nonzero u32 release rules.
struct LibraryRelease: Equatable {
    let id: String
    let release: String

    init?(_ key: String?) {
        guard let key, key.hasPrefix("cartridge:") else { return nil }
        let fields = key.dropFirst("cartridge:".count).split(separator: "@", omittingEmptySubsequences: false)
        guard fields.count == 2, let first = fields[0].utf8.first,
              (97...122).contains(first), fields[0].utf8.count <= 64,
              fields[0].utf8.allSatisfy({ (97...122).contains($0) || (48...57).contains($0) || $0 == 95 }),
              let version = UInt32(fields[1]), version > 0, String(version) == fields[1] else { return nil }
        id = String(fields[0])
        release = String(version)
    }

    var filename: String { id + "-" + release + ".roveapp" }
}

/// Static runtime accounting. Zero known native bytes does not mean
/// zero native allocation; the existing accounting is intentionally partial.
struct LibraryResources: Equatable {
    let reservedBytes: UInt64
    let knownNativeBytes: UInt64
    let instructionsPerFrame: Int
    let audioInput: Bool
    let audioOutput: Bool
    let noteInput: Bool
    let signalInputs: Int
    let signalOutputs: Int
    let controls: Int
    let actions: Int

    static func parse(_ rows: [[String]]) -> Self? {
        guard rows.count == 1, let row = rows.first, row.count == 12,
              row[0] == "resources", row[1] == "1",
              let reserved = UInt64(row[2]), let native = UInt64(row[3]),
              native <= reserved,
              let instructions = Int(row[4]), (0...256).contains(instructions),
              ["0", "1"].contains(row[5]), ["0", "1"].contains(row[6]),
              ["0", "1"].contains(row[7]),
              let inputs = Int(row[8]), (0...256).contains(inputs),
              let outputs = Int(row[9]), (0...256).contains(outputs),
              let controls = Int(row[10]), (0...256).contains(controls),
              let actions = Int(row[11]), (0...32).contains(actions) else { return nil }
        return Self(reservedBytes: reserved, knownNativeBytes: native,
                    instructionsPerFrame: instructions, audioInput: row[5] == "1",
                    audioOutput: row[6] == "1", noteInput: row[7] == "1",
                    signalInputs: inputs, signalOutputs: outputs, controls: controls,
                    actions: actions)
    }
}

struct LibraryInspection {
    let domain: String
    let labels: [String: String]
    let values: [String: Double]
    let layout: CartridgePages
    var resources: LibraryResources? = nil

    static func parse(descriptor: [[String]], ui: [[String]]) -> Self? {
        guard let first = descriptor.first, first.count == 2, first[0] == "domain",
              ["audio", "cv"].contains(first[1]), descriptor.count <= 257 else { return nil }
        var keys: [String] = []
        var labels: [String: String] = [:]
        var values: [String: Double] = [:]
        for row in descriptor.dropFirst() {
            guard row.count == 9, row[0] == "control", !row[1].isEmpty,
                  labels[row[1]] == nil, let normalized = Double(row[5]),
                  normalized.isFinite, (0...1).contains(normalized) else { return nil }
            keys.append(row[1])
            labels[row[1]] = row[2]
            values[row[1]] = normalized
        }
        guard let layout = CartridgePages.parse(ui, keys: keys) else { return nil }
        return Self(domain: first[1], labels: labels, values: values, layout: layout)
    }
}

struct LibraryRender {
    let domain: String
    let peak: Double
    let rms: Double
    let points: [(Double, Double)]
    let audio: Data?

    static func parse(_ rows: [[String]], audio: Data?) -> Self? {
        guard let header = rows.first, header.count == 4, header[0] == "result",
              ["audio", "cv"].contains(header[1]), let peak = Double(header[2]),
              let rms = Double(header[3]), peak.isFinite, rms.isFinite,
              (0...1).contains(peak), (0...1).contains(rms), rows.count == 251 else { return nil }
        var points: [(Double, Double)] = []
        for row in rows.dropFirst() {
            guard row.count == 3, row[0] == "point", let low = Double(row[1]),
                  let high = Double(row[2]), low.isFinite, high.isFinite, low <= high else { return nil }
            points.append((low, high))
        }
        guard header[1] == "cv" || audio != nil else { return nil }
        return Self(domain: header[1], peak: peak, rms: rms, points: points,
                    audio: header[1] == "audio" ? audio : nil)
    }
}

/// Uses the trusted preview CLI on a copied immutable release. No active
/// session pipe, preset, installation or main audio engine is touched.
enum LibraryPreviewWorker {
    private static func withRelease<T>(runtime: String, store: String, release: LibraryRelease,
                                       media: Bool, operation: (URL, URL) throws -> T) throws -> T {
        guard !runtime.isEmpty, !store.isEmpty else { throw AuthorWorkerError.limits }
        let fm = FileManager.default
        let folder = fm.temporaryDirectory.appendingPathComponent("rove-library-" + UUID().uuidString)
        try fm.createDirectory(at: folder, withIntermediateDirectories: false,
                               attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: folder) }
        let installed = URL(fileURLWithPath: store, isDirectory: true)
        let source = installed.appendingPathComponent(release.filename)
        let info = try source.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard info.isRegularFile == true, info.isSymbolicLink != true,
              let count = info.fileSize, (1...65536).contains(count) else { throw AuthorWorkerError.limits }
        let handle = try FileHandle(forReadingFrom: source)
        defer { try? handle.close() }
        guard let bytes = try handle.read(upToCount: 65537), bytes.count == count else {
            throw AuthorWorkerError.limits
        }
        let staged = folder.appendingPathComponent("cartridges", isDirectory: true)
        try fm.createDirectory(at: staged, withIntermediateDirectories: false)
        try bytes.write(to: staged.appendingPathComponent(release.filename), options: .withoutOverwriting)
        try AuthorWorker.stageMedia(from: media ? installed.deletingLastPathComponent().appendingPathComponent("media") : nil,
                                    into: folder)
        return try operation(folder, staged)
    }

    private static func rows(runtime: String, args: [String], folder: URL) throws -> [[String]] {
        let data = try AuthorWorker.run(executable: runtime, arguments: args, folder: folder, timeout: 30)
        return String(decoding: data, as: UTF8.self).split(separator: "\n").map {
            $0.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        }
    }

    /// Capture the chosen file once. Only the private copy is supplied to
    /// the runtime decoder; the original path never enters the worker.
    static func snapshotPreset(_ url: URL) throws -> Data {
        let info = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard url.pathExtension == "rovepreset", info.isRegularFile == true,
              info.isSymbolicLink != true, let count = info.fileSize,
              (1...65536).contains(count) else { throw AuthorWorkerError.limits }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        guard let data = try handle.read(upToCount: 65537), data.count == count else {
            throw AuthorWorkerError.limits
        }
        return data
    }

    private static func descriptor(runtime: String, identity: [String], folder: URL,
                                   preset: Data?) throws -> [[String]] {
        if let preset {
            guard (1...65536).contains(preset.count) else { throw AuthorWorkerError.limits }
            let copy = folder.appendingPathComponent("selected.rovepreset")
            try preset.write(to: copy, options: .withoutOverwriting)
            return try rows(runtime: runtime, args: ["preview", "load-preset"] + identity + [copy.path],
                            folder: folder)
        }
        return try rows(runtime: runtime, args: ["preview", "describe"] + identity, folder: folder)
    }

    static func inspect(runtime: String, store: String, release: LibraryRelease,
                        preset: Data? = nil) throws -> LibraryInspection {
        try withRelease(runtime: runtime, store: store, release: release, media: false) { folder, staged in
            let identity = [staged.path, release.id, release.release]
            let descriptor = try descriptor(runtime: runtime, identity: identity, folder: folder, preset: preset)
            let ui = try rows(runtime: runtime, args: ["preview", "ui"] + identity, folder: folder)
            guard var inspection = LibraryInspection.parse(descriptor: descriptor, ui: ui) else {
                throw AuthorWorkerError.failed("Invalid cartridge preview descriptor")
            }
            let resourceRows = try rows(runtime: runtime, args: ["preview", "resources"] + identity, folder: folder)
            guard let resources = LibraryResources.parse(resourceRows),
                  resources.controls == inspection.labels.count,
                  resources.actions == inspection.layout.actions.count,
                  resources.audioOutput == (inspection.domain == "audio") else {
                throw AuthorWorkerError.failed("Invalid cartridge resource response")
            }
            inspection.resources = resources
            return inspection
        }
    }

    static func render(runtime: String, store: String, release: LibraryRelease, note: Int,
                       preset: Data? = nil) throws -> LibraryRender {
        guard (0...127).contains(note) else { throw AuthorWorkerError.limits }
        return try withRelease(runtime: runtime, store: store, release: release, media: true) { folder, staged in
            let wav = folder.appendingPathComponent("audition.wav")
            let identity = [staged.path, release.id, release.release]
            var overrides: [String] = []
            if let preset {
                let description = try descriptor(runtime: runtime, identity: identity, folder: folder,
                                                 preset: preset)
                guard let inspection = LibraryInspection.parse(descriptor: description, ui: []) else {
                    throw AuthorWorkerError.failed("Invalid saved sound controls")
                }
                // Preserve the normalized f32 text emitted by the runtime.
                // All controls were validated above, including uniqueness.
                overrides = description.dropFirst().map { $0[1] + "=" + $0[5] }
                guard overrides.count == inspection.values.count else {
                    throw AuthorWorkerError.failed("Incomplete saved sound controls")
                }
            }
            let output = try rows(runtime: runtime, args: ["preview", "render"] + identity +
                [String(note), wav.path] + overrides, folder: folder)
            let info = try wav.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
            guard info.isRegularFile == true, info.isSymbolicLink != true,
                  let count = info.fileSize, (44...1048576).contains(count) else { throw AuthorWorkerError.limits }
            let handle = try FileHandle(forReadingFrom: wav)
            defer { try? handle.close() }
            guard let bytes = try handle.read(upToCount: 1048577), bytes.count == count,
                  let result = LibraryRender.parse(output, audio: bytes) else {
                throw AuthorWorkerError.failed("Invalid audition response")
            }
            return result
        }
    }
}
