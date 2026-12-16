import Foundation

/// Discovery only. Header filtering is not full preset validation: the
/// existing runtime decoder still validates the complete file on Load.
enum LibraryPresets {
    static func compatible(_ data: Data, id: String, release: String) -> Bool {
        let header = "ROVE-CARTRIDGE-PRESET 1\nid " + id + "\nrelease " + release + "\n"
        return data.count > header.utf8.count && data.starts(with: header.utf8)
    }

    // Optional user-authored metadata, not inferred DSP characteristics.
    // The full preset decoder remains authoritative and tags cannot affect it.
    private struct TagFile: Decodable {
        let version: Int
        let id: String
        let release: String
        let tags: [String]
    }

    static func tags(for preset: URL, id: String, release: String) -> [String] {
        let sidecar = preset.appendingPathExtension("tags.json")
        let fields: Set<URLResourceKey> = [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]
        guard let info = try? sidecar.resourceValues(forKeys: fields),
              info.isRegularFile == true, info.isSymbolicLink != true,
              let count = info.fileSize, (1...4096).contains(count),
              let handle = try? FileHandle(forReadingFrom: sidecar) else { return [] }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: 4097), data.count <= 4096,
              let metadata = try? JSONDecoder().decode(TagFile.self, from: data),
              metadata.version == 1, metadata.id == id, metadata.release == release,
              metadata.tags.count <= 12 else { return [] }
        var result: [String] = []
        var seen = Set<String>()
        for raw in metadata.tags {
            guard !raw.unicodeScalars.contains(where: {
                CharacterSet.controlCharacters.contains($0)
            }) else { return [] }
            let tag = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !tag.isEmpty, tag.utf8.count <= 64 else { return [] }
            let key = tag.folding(options: [.caseInsensitive, .diacriticInsensitive],
                                  locale: Locale(identifier: "en_US_POSIX"))
            if seen.insert(key).inserted { result.append(tag) }
        }
        return result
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
        // macOS may enumerate /private/var while the supplied root uses /var.
        // Normalize ancestor aliases only after rejecting a symlink root.
        let rootComponents = directory.resolvingSymlinksInPath().standardizedFileURL.pathComponents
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
            let components = file.resolvingSymlinksInPath().standardizedFileURL.pathComponents
            guard components.starts(with: rootComponents), components.count > rootComponents.count else { continue }
            let relative = Array(components.dropFirst(rootComponents.count))
            let folders = Array(relative.dropLast())
            let title = file.deletingPathExtension().lastPathComponent
            let soundTags = tags(for: file, id: id, release: release)
            let tagLine = soundTags.isEmpty ? [] : ["Tags: " + soundTags.joined(separator: ", ")]
            result.append(LibraryChoice(value: file, title: title,
                path: folders.isEmpty ? ["Saved sounds"] : ["Saved sounds"] + folders,
                detail: ([relative.joined(separator: " / ")] + tagLine).joined(separator: " · "),
                preview: LibraryPreview(symbol: "waveform", summary: "Saved sound for this cartridge release.",
                                        facts: ["Cartridge: " + id, "Release " + release] + tagLine,
                                        action: "Load preset"),
                presetSource: LibraryPresetSource(url: file, releaseKey: "cartridge:" + id + "@" + release)))
        }
        return result
    }
}
