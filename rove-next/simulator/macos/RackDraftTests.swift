import Foundation

@main
struct RackDraftTests {
    static func main() {
        let rows = [
            ["package", "synth", "1", "Synth", "1", "0"],
            ["mod-target", "synth", "1", "gain"],
            ["package", "adsr", "1", "ADSR", "0", "0"],
            ["port", "adsr", "1", "in", "gate", "Gate"],
            ["port", "adsr", "1", "in", "attack", "Cv"],
            ["port", "adsr", "1", "out", "envelope", "Cv"],
            ["package", "delay", "1", "Delay", "1", "1"]
        ]
        guard let packages = RackPackage.parse(rows), packages.count == 3 else {
            fatalError("catalog parsing")
        }
        precondition(RackPackage.parse([["port", "missing", "1", "in", "gate", "Gate"]]) == nil)
        precondition(RackPackage.parse(rows + [rows[0]]) == nil)
        var draft = RackDraft()
        precondition(draft.operations() == nil)
        for package in [packages[2], packages[0], packages[1], packages[2], packages[1]] {
            precondition(draft.add(package))
        }
        draft.remove(0)
        precondition(draft.output == nil)
        draft.output = 3
        precondition(draft.connect(kind: .audio, from: 1, to: 3, source: "", target: "", depth: 1, delayed: false))
        precondition(!draft.connect(kind: .audio, from: 3, to: 3, source: "", target: "", depth: 1, delayed: false))
        precondition(!draft.connect(kind: .audio, from: 1, to: 3, source: "", target: "", depth: 1, delayed: true))
        precondition(!draft.connect(kind: .audio, from: 2, to: 3, source: "", target: "", depth: 1, delayed: false))
        precondition(draft.connect(kind: .cv, from: 2, to: 4, source: "envelope", target: "attack", depth: 1, delayed: false))
        precondition(!draft.connect(kind: .cv, from: 4, to: 2, source: "envelope", target: "attack", depth: 1, delayed: false))
        precondition(!draft.connect(kind: .cv, from: 4, to: 2, source: "envelope", target: "gate", depth: 1, delayed: true))
        precondition(draft.connect(kind: .cv, from: 4, to: 2, source: "envelope", target: "attack", depth: 1, delayed: true))
        precondition(draft.connect(kind: .modulation, from: 2, to: 1, source: "envelope", target: "gain", depth: -0.5, delayed: false))
        precondition(!draft.connect(kind: .modulation, from: 2, to: 1, source: "envelope", target: "gain", depth: 0.5, delayed: false))
        precondition(!draft.connect(kind: .modulation, from: 2, to: 3, source: "envelope", target: "mix", depth: 0.5, delayed: false))
        precondition(draft.operations() == [
            "add:synth:1", "add:adsr:1", "add:delay:1", "add:adsr:1",
            "audio:0:2:0", "cv:1:envelope:3:attack:0", "cv:3:envelope:1:attack:1",
            "mod:1:envelope:0:gain:-0.5", "out:2"
        ])
        draft.remove(2)
        precondition(draft.routes.count == 1)
        if let route = draft.routes.first { draft.disconnect(route.id) }
        precondition(draft.routes.isEmpty)
        draft.remove(3)
        precondition(draft.operations() == nil)
        print("Rack draft parsing, validation and ID remapping passed")
    }
}
