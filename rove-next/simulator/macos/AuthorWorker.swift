import Foundation
#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#endif

// A fresh trusted runtime process for each operation. Not a security sandbox
// for arbitrary native code; cartridges remain data / bounded DSP programs.
enum AuthorWorkerError: Error, LocalizedError {
    case limits, timeout, outputLimit, mediaLimit, failed(String)

    var errorDescription: String? {
        switch self {
        case .limits: return "Invalid worker limits"
        case .timeout: return "App Maker worker exceeded its time limit"
        case .outputLimit: return "App Maker worker exceeded its output limit"
        case .mediaLimit: return "Invalid or oversized lab media input"
        case .failed(let message): return message
        }
    }
}

private final class WorkerDeadline {
    private let lock = NSLock()
    private var finished = false
    private var expired = false

    func expire(_ process: Process) {
        lock.lock()
        defer { lock.unlock() }
        if !finished && process.isRunning {
            expired = true
            _ = kill(process.processIdentifier, SIGKILL)
        }
    }

    func finish() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        finished = true
        return expired
    }
}

enum AuthorWorker {
    static func run(executable: String, arguments: [String], folder: URL,
                    timeout: TimeInterval = 30, maxOutput: Int = 1_048_576) throws -> Data {
        guard timeout.isFinite, timeout > 0, timeout <= 120,
              maxOutput > 0, maxOutput <= 1_048_576 else { throw AuthorWorkerError.limits }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments
        process.currentDirectoryURL = folder
        process.environment = ["HOME": folder.path, "TMPDIR": folder.path,
                               "PATH": "/usr/bin:/bin", "LANG": "C",
                               "ROVE_MEDIA_STORE": folder.appendingPathComponent("media").path]
        process.standardInput = FileHandle.nullDevice
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        let deadline = WorkerDeadline()
        try process.run()
        try? pipe.fileHandleForWriting.close()
        let watchdog = DispatchWorkItem { deadline.expire(process) }
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + timeout, execute: watchdog)
        defer {
            _ = deadline.finish()
            watchdog.cancel()
            if process.isRunning { _ = kill(process.processIdentifier, SIGKILL) }
            process.waitUntilExit()
            try? pipe.fileHandleForReading.close()
        }
        var data = Data()
        while let chunk = try pipe.fileHandleForReading.read(upToCount: 4096), !chunk.isEmpty {
            guard chunk.count <= maxOutput - data.count else { throw AuthorWorkerError.outputLimit }
            data.append(chunk)
        }
        process.waitUntilExit()
        if deadline.finish() { throw AuthorWorkerError.timeout }
        guard process.terminationStatus == 0 else {
            let message = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            throw AuthorWorkerError.failed(message.isEmpty ? "App Maker worker exited with status \(process.terminationStatus)" : message)
        }
        return data
    }

    // Copy bounded, explicitly selected media into the private lab. No links
    // back to the production store; the worker can write only its lab assets
    // through the trusted author commands (not an OS filesystem restriction).
    static func stageMedia(from source: URL?, into folder: URL) throws {
        let fm = FileManager.default
        let target = folder.appendingPathComponent("media")
        try fm.createDirectory(at: target, withIntermediateDirectories: false,
                               attributes: [.posixPermissions: 0o700])
        guard let source, fm.fileExists(atPath: source.path) else { return }
        let directory = try source.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        guard directory.isDirectory == true, directory.isSymbolicLink != true else { throw AuthorWorkerError.mediaLimit }
        let keys: Set<URLResourceKey> = [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]
        var count = 0
        var total = 0
        guard let entries = fm.enumerator(at: source, includingPropertiesForKeys: Array(keys),
                                          options: [.skipsSubdirectoryDescendants]) else {
            throw AuthorWorkerError.mediaLimit
        }
        for case let file as URL in entries where file.pathExtension == "wav" {
            let values = try file.resourceValues(forKeys: keys)
            guard values.isRegularFile == true, values.isSymbolicLink != true,
                  let size = values.fileSize, size > 0, size <= 8_454_144,
                  count < 1024, size <= 536_870_912 - total else { throw AuthorWorkerError.mediaLimit }
            count += 1
            total += size
            try fm.copyItem(at: file, to: target.appendingPathComponent(file.lastPathComponent))
        }
    }
}
