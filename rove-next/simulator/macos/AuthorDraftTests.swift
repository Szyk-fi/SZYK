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
        var styled = AuthorDraft(engine: engines[0])
        styled.id = "styled"
        styled.theme = "amber"
        styled.widgets["gain"] = "knob"
        styled.order = ["decay", "gain"]
        styled.addAction()
        guard let source = styled.source() else { fatalError("source") }
        let sourceRows = source.split(separator: "\n").map { [String($0)] }
        guard var reopened = AuthorDraft.reopen(sourceRows, engines: engines) else { fatalError("reopen") }
        precondition(reopened.source() == source)
        precondition(reopened.order == ["decay", "gain"])
        reopened.addAction()
        precondition(reopened.actions[0].id != reopened.actions[1].id)
        precondition(AuthorDraft.reopen(sourceRows + [["extra"]], engines: engines) == nil)
        let invalid = source.replacingOccurrences(of: "widget gain knob", with: "widget unknown knob")
        precondition(AuthorDraft.reopen(invalid.split(separator: "\n").map { [String($0)] }, engines: engines) == nil)
        let layout = [["theme", "amber"], ["widget", "gain", "knob"], ["page", "main", "Main"],
                      ["member", "main", "gain"], ["member", "main", "decay"]]
        precondition(CartridgePages.parse(layout, keys: ["gain", "decay"])?.widgets["gain"] == "knob")
        precondition(CartridgePages.parse(layout + [["theme", "ice"]], keys: ["gain", "decay"]) == nil)
        precondition(CartridgePages.parse(layout + [["widget", "unknown", "knob"]], keys: ["gain", "decay"]) == nil)
        let art = "rect 0 0 1000 1000 ABCDEF\nbar 10 20 800 50 ff9900 gain"
        styled.artworkText = art
        guard let artSource = styled.source(), let scene = ArtShape.scene(art, keys: ["gain"]) else {
            fatalError("art source")
        }
        precondition(artSource.contains("ROVE-UI 3\n"))
        precondition(scene[0].source == "rect 0 0 1000 1000 abcdef")
        precondition(scene[1].width(values: ["gain": 0.25]) == 200)
        precondition(scene[1].width(values: ["gain": 1.5]) == 800)
        precondition(scene[1].width(values: ["gain": .nan]) == 0)
        precondition(scene[1].width(values: [:]) == 0)
        let reopenedArt = AuthorDraft.reopen(artSource.split(separator: "\n").map { [String($0)] }, engines: engines)
        precondition(reopenedArt?.source() == artSource)
        precondition(CartridgePages.parse(layout + [["art", scene[1].source]], keys: ["gain", "decay"])?.artwork == [scene[1]])
        for bad in ["rect 990 0 20 1 ffffff", "rect 0 0 0 1 ffffff", "line 1 1 1 1 ffffff",
                    "bar 0 0 1 1 ffffff missing", "rect 0 0 1 1 #ffffff",
                    "rect 0 0 1 1 ffffff extra", "rect -1 0 1 1 ffffff"] {
            precondition(ArtShape.scene(bad, keys: ["gain"]) == nil)
        }
        let maxScene = Array(repeating: "rect 0 0 1 1 ffffff", count: 32)
        precondition(ArtShape.scene(maxScene.joined(separator: "\n"), keys: [])?.count == 32)
        precondition(ArtShape.scene((maxScene + [maxScene[0]]).joined(separator: "\n"), keys: []) == nil)
        styled.artworkText = "bar 0 0 1 1 ffffff unknown"
        precondition(styled.source() == nil)
        let meter = ArtShape.parse("meter 0 0 800 100 ffffff fft:512", keys: [])!
        var bins = Array(repeating: 0.0, count: 513)
        bins[512] = 0.25
        precondition(meter.width(values: [:], telemetry: ArtTelemetry(spectrum: bins)) == 200)
        precondition(meter.width(values: [:]) == 0)
        bins[512] = .infinity
        precondition(meter.width(values: [:], telemetry: ArtTelemetry(spectrum: bins)) == 0)
        precondition(ArtTelemetry(peak: 2, rms: -1).value("peak") == 1)
        precondition(ArtTelemetry(peak: 2, rms: -1).value("rms") == 0)
        for key in ["fft:513", "fft:-1", "fft:+1", "fft:", "microphone", "other.gain"] {
            precondition(ArtShape.parse("meter 0 0 800 100 ffffff " + key, keys: ["gain"]) == nil)
        }
        styled.artworkText = meter.source
        guard let reactive = styled.source() else { fatalError("reactive source") }
        precondition(reactive.contains("ROVE-UI 4"))
        precondition(AuthorDraft.reopen(reactive.split(separator: "\n").map { [String($0)] }, engines: engines)?.source() == reactive)
        let oldVersion = reactive.replacingOccurrences(of: "ROVE-UI 4", with: "ROVE-UI 3")
        precondition(AuthorDraft.reopen(oldVersion.split(separator: "\n").map { [String($0)] }, engines: engines) == nil)
        guard let pulse = ArtShape.parse("pulse 100 100 800 800 ffffff 2000", keys: []) else {
            fatalError("pulse")
        }
        precondition(pulse.pulseScale(milliseconds: 0) == 0.25)
        precondition(pulse.pulseScale(milliseconds: 1000) == 1)
        precondition(pulse.pulseScale(milliseconds: 2000) == 0.25)
        precondition(pulse.pulseScale(milliseconds: 500) == 0.625)
        precondition(pulse.pulseScale(milliseconds: .infinity) == 0.25)
        for period in ["999", "10001", "-1000", "nan", "0", "1.5"] {
            precondition(ArtShape.parse("pulse 0 0 800 800 ffffff " + period, keys: []) == nil)
        }
        styled.artworkText = pulse.source + "\n" + meter.source
        guard let animated = styled.source() else { fatalError("animated source") }
        precondition(animated.contains("ROVE-UI 5"))
        precondition(AuthorDraft.reopen(animated.split(separator: "\n").map { [String($0)] }, engines: engines)?.source() == animated)
        precondition(AuthorDraft.reopen(animated.replacingOccurrences(of: "ROVE-UI 5", with: "ROVE-UI 4").split(separator: "\n").map { [String($0)] }, engines: engines) == nil)
        let executable = AuthorEngine(id: "program_stereo", version: "1", title: "Program",
            parameters: (0..<4).map { AuthorParameter(id: "p\($0)", label: "P\($0)", live: true, initial: 0.5) })
        var executableDraft = AuthorDraft(engine: executable)
        executableDraft.programText = "ROVE-DSP 1\nparam 2 0\nmul 0 0 2\nmul 1 1 2\nout 0 1"
        guard let executableSource = executableDraft.source() else { fatalError("program source") }
        precondition(executableSource.contains("\ndsp\nROVE-DSP 1\n"))
        precondition(AuthorDraft.reopen(executableSource.split(separator: "\n").map { [String($0)] }, engines: [executable])?.source() == executableSource)
        executableDraft.programText += "\nui\n"
        precondition(executableDraft.source() == nil)
        let wave = AuthorEngine(id: "plaits_wavetable", version: "1", title: "Wave",
            parameters: ["gain", "harmonics", "timbre", "morph"].map {
                AuthorParameter(id: $0, label: $0, live: true, initial: 0.5)
            })
        let terrain = AuthorEngine(id: "plaits_terrain", version: "1", title: "Terrain", parameters: wave.parameters)
        var waveDraft = AuthorDraft(engine: wave)
        var bank = AuthorAsset(header: "ROVE-WAVETABLE 1", bytes: Array(repeating: 0, count: 8192))
        bank.bytes[0] = 128
        bank.bytes[8191] = 127
        waveDraft.bankText = bank.text
        guard let waveSource = waveDraft.source() else { fatalError("wave source") }
        precondition(waveSource.contains("\nbank\nROVE-WAVETABLE 1\n80"))
        let waveRows = waveSource.split(separator: "\n").map { [String($0)] }
        precondition(AuthorDraft.reopen(waveRows, engines: [wave, terrain])?.source() == waveSource)
        precondition(AuthorAsset.decode(bank.text, engine: terrain.id) == nil)
        precondition(AuthorAsset.decode(bank.text + "extra", engine: wave.id) == nil)
        precondition(AuthorAsset.decode("ROVE-WAVETABLE 1\nff\n", engine: wave.id) == nil)
        waveDraft.select(terrain)
        precondition(waveDraft.bankText.isEmpty)
        waveDraft.bankText = bank.text
        precondition(waveDraft.source() == nil)
        var phrase = SpeechPhrase()
        phrase.words = [SpeechPhrase.Word(bytes: [0x12, 0x34], gap: 4),
                        SpeechPhrase.Word(bytes: [0x56], gap: 8)]
        guard let phraseAsset = phrase.asset, var restoredPhrase = SpeechPhrase(phraseAsset) else {
            fatalError("phrase roundtrip")
        }
        precondition(phraseAsset.bytes == [2, 4, 2, 0, 0x12, 0x34, 0, 1, 0, 0x56])
        precondition(restoredPhrase.words[0].gap == 4 && restoredPhrase.words[1].gap == 0)
        restoredPhrase.move(0, 1)
        precondition(restoredPhrase.words[0].bytes == [0x56])
        precondition(restoredPhrase.asset?.bytes == [2, 0, 1, 0, 0x56, 0, 2, 0, 0x12, 0x34])
        restoredPhrase.words[0].gap = 33
        precondition(restoredPhrase.asset == nil)
        precondition(SpeechPhrase(AuthorAsset(header: "ROVE-LPC-PHRASE 1",
                                              bytes: Array(phraseAsset.bytes.dropLast()))) == nil)
        precondition(SpeechPhrase(AuthorAsset(header: "ROVE-LPC-PHRASE 1",
                                              bytes: phraseAsset.bytes + [0])) == nil)
        precondition(SpeechPhrase(AuthorAsset(header: "ROVE-LPC-WORD 1", bytes: [0x12]))?.words.count == 1)
        print("Author catalog, pages, actions, artwork, animation, DSP, assets, phrases and source reopening passed")
    }
}
