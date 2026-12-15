import Foundation

@main
struct WorkerTests {
    static func main() throws {
        let fm = FileManager.default
        let folder = fm.temporaryDirectory.appendingPathComponent("rove-worker-test-" + UUID().uuidString)
        try fm.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: folder) }
        let source = folder.appendingPathComponent("source")
        try fm.createDirectory(at: source, withIntermediateDirectories: false)
        let asset = source.appendingPathComponent("test.wav")
        try Data([1, 2, 3]).write(to: asset)
        try AuthorWorker.stageMedia(from: source, into: folder)
        let copied = folder.appendingPathComponent("media/test.wav")
        try Data([4]).write(to: copied)
        let original = try Data(contentsOf: asset)
        precondition(original == Data([1, 2, 3]))
        let success = try AuthorWorker.run(executable: "/bin/sh", arguments: ["-c", "printf ok"], folder: folder)
        precondition(success == Data("ok".utf8))
        do {
            _ = try AuthorWorker.run(executable: "/bin/sh", arguments: ["-c", "printf 12345"], folder: folder, maxOutput: 4)
            fatalError("output limit not enforced")
        } catch AuthorWorkerError.outputLimit { }
        do {
            _ = try AuthorWorker.run(executable: "/bin/sh", arguments: ["-c", "exec sleep 10"], folder: folder, timeout: 0.1)
            fatalError("deadline not enforced")
        } catch AuthorWorkerError.timeout { }
        do {
            _ = try AuthorWorker.run(executable: "/bin/sh", arguments: ["-c", "printf rejected; exit 7"], folder: folder)
            fatalError("worker failure not detected")
        } catch AuthorWorkerError.failed(let message) { precondition(message == "rejected") }
        let second = try AuthorWorker.run(executable: "/bin/sh", arguments: ["-c", "printf recovered"], folder: folder)
        precondition(second == Data("recovered".utf8))
        print("PASS: staged media independence, output, timeout, worker failure and restart")
    }
}
