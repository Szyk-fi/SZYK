import Foundation

/// Discovery only. Header filtering is not full preset validation: the
/// existing runtime decoder still validates the complete file on Load.
enum LibraryPresets {
    static func compatible(_ data: Data, id: String, release: String) -> Bool {
        guard let text = String(data: data, encoding: .utf8) else { return false }
        let lines = text.split(separator: "\n", maxSplits: 3, omittingEmptySubsequences: false)
        return lines.count == 4 && lines[0] == "ROVE-CARTRIDGE-PRESET 1"
            && lines[1] == "id " + id && lines[2] == "release " + release
    }

    /// The lab's preset directory is user-owned. Never follow symlinks, and
    /// bound discovery work even when it contains unrelated files.
    static func choices(directory: URL, id: String, release: String) throws -> [LibraryChoice<URL>] {
        let fm = FileManager.default
        let fields: Set<URLResourceKey> = [.isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]
        let root = try directory.resourceValues(forKeys: fields)
        guard root.isDirectory == true, root.isSymbolicLink != true,
              let entries = fm.enumerator(at: directory, includingPropertiesForKeys: Array(fields),
                                          options: [.skipsHiddenFiles]) else { return [] }
        var result: [LibraryChoice<URL>] = []
        var scanned = 0
        for case let file as URL in entries {
            scanned += 1
            if scanned > 4096 || result.count >= 1024 { break }
            let info = try? file.resourceValues(forKeys: fields)
            if info?.isSymbolicLink == true || entries.level > 4 {
                entries.skipDescendants()
                continue
            }
            guard info?.isRegularFile == true, file.pathExtension == "rovepreset",
                  let count = info?.fileSize, (1...65536).contains(count),
                  let handle = try? FileHandle(forReadingFrom: file) else { continue }
            let data = try? handle.read(upToCount: 512)
            try? handle.close()
            guard let data, compatible(data, id: id, release: release) else { continue }
            let relative = Array(file.pathComponents.dropFirst(directory.pathComponents.count))
            let folders = Array(relative.dropLast())
            let title = file.deletingPathExtension().lastPathComponent
            result.append(LibraryChoice(value: file, title: title,
                path: folders.isEmpty ? ["Saved sounds"] : ["Saved sounds"] + folders,
                detail: relative.joined(separator: " / "),
                preview: LibraryPreview(symbol: "waveform", summary: "Saved sound for this cartridge release.",
                                        facts: ["Cartridge: " + id, "Release " + release],
                                        action: "Load preset")))
        }
        return result
    }
}
