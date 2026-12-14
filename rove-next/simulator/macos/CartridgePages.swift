import Foundation

struct CartridgePage: Identifiable {
    let id: String
    let title: String
    var controls: [String] = []
}

struct CartridgeAction: Identifiable {
    let id: String
    let title: String
}

struct CartridgePages {
    var pages: [CartridgePage] = []
    var actions: [CartridgeAction] = []
    var theme: String?
    var widgets: [String: String] = [:]
    var artwork: [ArtShape] = []
    static let themes = ["mint", "amber", "ice", "magenta", "mono"]

    static func parse(_ rows: [[String]], keys: [String]) -> CartridgePages? {
        var result = CartridgePages()
        var members = Set<String>()
        let expected = Set(keys)
        guard expected.count == keys.count else { return nil }
        if rows.isEmpty { return result } // V1 descriptor-generated controls
        for row in rows {
            if row.first == "art" {
                guard row.count == 2, result.artwork.count < ArtShape.maximum,
                      let shape = ArtShape.parse(row[1], keys: expected) else { return nil }
                if shape.kind == .bitmap && result.artwork.filter({ $0.kind == .bitmap }).count >= ArtShape.maximumBitmaps { return nil }
                result.artwork.append(shape)
                continue
            }
            if row.first == "theme" {
                guard row.count == 2, result.theme == nil, themes.contains(row[1]) else { return nil }
                result.theme = row[1]
                continue
            }
            guard row.count == 3, !row[1].isEmpty, !row[2].isEmpty else { return nil }
            switch row[0] {
            case "widget":
                guard expected.contains(row[1]), result.widgets[row[1]] == nil,
                      ["slider", "knob"].contains(row[2]) else { return nil }
                result.widgets[row[1]] = row[2]
            case "page":
                guard result.pages.count < 16,
                      !result.pages.contains(where: { $0.id == row[1] }) else { return nil }
                result.pages.append(CartridgePage(id: row[1], title: row[2]))
            case "member":
                guard let index = result.pages.firstIndex(where: { $0.id == row[1] }),
                      expected.contains(row[2]), members.insert(row[2]).inserted else { return nil }
                result.pages[index].controls.append(row[2])
            case "action":
                guard result.actions.count < 32,
                      !result.actions.contains(where: { $0.id == row[1] }) else { return nil }
                result.actions.append(CartridgeAction(id: row[1], title: row[2]))
            default: return nil
            }
        }
        guard !result.pages.isEmpty, result.pages.allSatisfy({ !$0.controls.isEmpty }),
              members == expected else { return nil }
        return result
    }

    static func changes(_ rows: [[String]], keys: [String]) -> [String: Double]? {
        let expected = Set(keys)
        var result: [String: Double] = [:]
        for row in rows {
            guard row.count == 3, row[0] == "change", expected.contains(row[1]),
                  result[row[1]] == nil, let value = Double(row[2]), value.isFinite,
                  (0...1).contains(value) else { return nil }
            result[row[1]] = value
        }
        return result
    }
}
