import Foundation

extension AuthorDraft {
    /// Called only on source returned by the Rust inspect command. Still check
    /// every field, and publish a complete candidate or leave the editor intact.
    static func reopen(_ rows: [[String]], engines: [AuthorEngine]) -> AuthorDraft? {
        guard rows.allSatisfy({ $0.count == 1 }) else { return nil }
        let lines = rows.map { $0[0] }
        guard lines.count >= 6, lines[0] == "ROVE-AUTHOR 1" else { return nil }
        func field(_ index: Int, _ prefix: String) -> String? {
            guard lines[index].hasPrefix(prefix) else { return nil }
            return String(lines[index].dropFirst(prefix.count))
        }
        guard let id = field(1, "id "), let version = field(2, "release "),
              let release = Int(version), let title = field(3, "title "),
              let icon = field(4, "icon "), let engineID = field(5, "engine "),
              let engine = engines.first(where: { $0.id == engineID }) else { return nil }
        var draft = AuthorDraft(engine: engine)
        draft.id = id
        draft.title = title
        draft.release = release
        draft.icon = icon
        var i = 6
        var defaults = Set<String>()
        while i < lines.count, lines[i].hasPrefix("default ") {
            let pair = lines[i].dropFirst(8).split(separator: "=", omittingEmptySubsequences: false)
            guard pair.count == 2, let value = Double(pair[1]),
                  draft.values[String(pair[0])] != nil, defaults.insert(String(pair[0])).inserted else { return nil }
            draft.values[String(pair[0])] = value
            i += 1
        }
        if i < lines.count, lines[i] == "dsp" {
            guard engine.id == "program_stereo" else { return nil }
            i += 1
            let start = i
            while i < lines.count && lines[i] != "ui" { i += 1 }
            draft.programText = lines[start..<i].joined(separator: "\n")
        }
        if i < lines.count, lines[i] == "bank" {
            guard i + 2 < lines.count, draft.programText.isEmpty else { return nil }
            let text = lines[i+1...i+2].joined(separator: "\n") + "\n"
            guard let asset = AuthorAsset.decode(text, engine: engine.id) else { return nil }
            draft.bankText = asset.text
            i += 3
        }
        // V1 sources are reopened with a generated Main page.
        if i == lines.count { return draft.source() == nil ? nil : draft }
        guard lines[i] == "ui", i + 1 < lines.count,
              ["ROVE-UI 1", "ROVE-UI 2", "ROVE-UI 3", "ROVE-UI 4", "ROVE-UI 5", "ROVE-UI 6"].contains(lines[i+1]) else { return nil }
        let reactiveVersion = lines[i+1] == "ROVE-UI 4"
        let animatedVersion = lines[i+1] == "ROVE-UI 5"
        let bitmapVersion = lines[i+1] == "ROVE-UI 6"
        let artVersion = bitmapVersion || animatedVersion || reactiveVersion || lines[i+1] == "ROVE-UI 3"
        let visual = lines[i+1] != "ROVE-UI 1"
        i += 2
        draft.pages = []
        draft.assignments = [:]
        draft.order = []
        while i < lines.count {
            let line = lines[i]
            i += 1
            if line == "end-ui" {
                guard let shapes = ArtShape.scene(draft.artworkText, keys: Set(engine.parameters.map(\.id))),
                      shapes.contains(where: { $0.kind == .bitmap }) == bitmapVersion,
                      bitmapVersion || shapes.contains(where: { $0.kind == .pulse }) == animatedVersion,
                      bitmapVersion || animatedVersion || shapes.contains(where: { $0.kind == .meter }) == reactiveVersion else { return nil }
                return i == lines.count && (!artVersion || !draft.artworkText.isEmpty) && draft.source() != nil ? draft : nil
            }
            if artVersion && line.hasPrefix("art ") {
                if !draft.artworkText.isEmpty { draft.artworkText += "\n" }
                draft.artworkText += String(line.dropFirst(4))
                continue
            }
            if visual && line.hasPrefix("theme ") {
                guard draft.theme == nil else { return nil }
                draft.theme = String(line.dropFirst(6))
                continue
            }
            if visual && line.hasPrefix("widget ") {
                let parts = line.split(separator: " ")
                guard parts.count == 3, draft.widgets[String(parts[1])] == nil else { return nil }
                draft.widgets[String(parts[1])] = String(parts[2])
                continue
            }
            let heading = line.split(separator: " ", maxSplits: 2)
            guard heading.count == 3 else { return nil }
            let id = String(heading[1]), title = String(heading[2])
            if heading[0] == "page" {
                draft.pages.append(AuthorPage(id: id, title: title))
                while i < lines.count && lines[i] != "end" {
                    guard lines[i].hasPrefix("control ") else { return nil }
                    let key = String(lines[i].dropFirst(8))
                    guard draft.assignments[key] == nil else { return nil }
                    draft.assignments[key] = id
                    draft.order.append(key)
                    i += 1
                }
            } else if heading[0] == "action" {
                var steps: [AuthorStep] = []
                while i < lines.count && lines[i] != "end" {
                    let parts = lines[i].split(separator: " ")
                    guard parts.count == 3, let op = AuthorOperation(rawValue: String(parts[0])),
                          let value = Double(parts[2]) else { return nil }
                    steps.append(AuthorStep(operation: op, control: String(parts[1]), value: value))
                    i += 1
                }
                draft.actions.append(AuthorAction(id: id, title: title, steps: steps))
            } else { return nil }
            guard i < lines.count, lines[i] == "end" else { return nil }
            i += 1
        }
        return nil
    }
}
