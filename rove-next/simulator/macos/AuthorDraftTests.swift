import Foundation

@main
struct AuthorDraftTests {
    static func main() {
        let rows = [
            ["engine", "synth", "1", "Synth"],
            ["parameter", "synth", "gain", "Gain", "Live", "0.5", "0", "1", "Linear"],
            ["parameter", "synth", "decay", "Decay", "Prepare", "0.25", "0", "1", "Linear"],
            ["engine", "adsr", "1", "ADSR"],
            ["parameter", "adsr", "attack", "Attack", "Live", "0.3", "0", "1", "Linear"]
        ]
        guard let engines = AuthorEngine.parse(rows), engines.count == 2 else { fatalError("catalog") }
        precondition(AuthorEngine.parse(rows + [rows[1]]) == nil)
        precondition(AuthorEngine.parse(rows + [["parameter", "adsr", "x", "X", "Live", "nan", "0", "1", "Linear"]]) == nil)
        var draft = AuthorDraft(engine: engines[0])
        precondition(draft.source()?.contains("default gain=0.5\n") == true)
        draft.id = "../bad"
        precondition(draft.source() == nil)
        draft.id = "valid"
        draft.title = "Injected\nengine"
        precondition(draft.source() == nil)
        draft.title = "Valid"
        draft.addPage()
        precondition(draft.source() == nil)
        draft.assignments["decay"] = draft.pages[1].id
        precondition(draft.source()?.contains("page page_1 Page 2\ncontrol decay\nend") == true)
        draft.addAction()
        draft.actions[0].steps[0].control = "decay"
        precondition(draft.source() == nil)
        draft.actions[0].steps[0].control = "gain"
        draft.actions[0].steps[0].operation = .add
        draft.actions[0].steps[0].value = -0.5
        precondition(draft.source()?.contains("add gain -0.5") == true)
        draft.actions[0].steps[0].value = .nan
        precondition(draft.source() == nil)
        draft.actions[0].steps[0].value = 0.1
        draft.removePage(draft.pages[1].id)
        precondition(draft.assignments["decay"] == "main")
        precondition(draft.source() != nil)
        draft.select(engines[1])
        precondition(draft.actions.isEmpty && draft.pages.count == 1 && draft.icon == "envelope")
        precondition(draft.source()?.contains("engine adsr\ndefault attack=0.3") == true)
        print("Author catalog, pages, actions and source generation passed")
    }
}
