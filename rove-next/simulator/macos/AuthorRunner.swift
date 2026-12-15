import Foundation

struct AuthorResult {
    let rows: [[String]]
    let audio: Data?
}

enum AuthorRunner {
    static func invoke(runtime: String, args: [String]) throws -> [[String]] {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("rove-worker-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false,
                                                 attributes: [.posixPermissions: 0o700])
        defer { try? FileManager.default.removeItem(at: folder) }
        let media = args.first == "catalog" ? nil : runtimeEnvironment()["ROVE_MEDIA_STORE"].map {
            URL(fileURLWithPath: $0)
        }
        try AuthorWorker.stageMedia(from: media, into: folder)
        let data = try AuthorWorker.run(executable: runtime, arguments: ["author"] + args,
                                        folder: folder, timeout: 120)
        let text = String(decoding: data, as: UTF8.self)
        return text.split(separator: "\n").map {
            $0.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        }
    }

    // Only the generated source and optional WAV live in a private temporary
    // directory. The explicit export destination is the sole persistent write.
    static func run(runtime: String, source: String, command: String, output: URL?) throws -> AuthorResult {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("rove-author-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false,
                                                 attributes: [.posixPermissions: 0o700])
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appendingPathComponent("draft.rovesrc")
        try Data(source.utf8).write(to: file, options: .withoutOverwriting)
        switch command {
        case "check":
            return AuthorResult(rows: try invoke(runtime: runtime, args: ["check", file.path]), audio: nil)
        case "audition":
            let wav = folder.appendingPathComponent("preview.wav")
            let rows = try invoke(runtime: runtime, args: ["audition", file.path, "69", wav.path])
            return AuthorResult(rows: rows, audio: try Data(contentsOf: wav))
        case "export":
            guard let output else { throw HostError(message: "Choose an export destination") }
            return AuthorResult(rows: try invoke(runtime: runtime, args: ["export", file.path, output.path]), audio: nil)
        default:
            throw HostError(message: "Unknown author operation")
        }
    }
}
