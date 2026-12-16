import AppKit
import AVFoundation
import SwiftUI

struct AuthorEditor: View {
    let engines: [AuthorEngine]
    let runtime: String
    let workspace: URL
    @Environment(\.dismiss) private var dismiss
    @State private var draft: AuthorDraft
    @State private var page = 0
    @State private var busy = false
    @State private var message = "Design a cartridge using a trusted engine."
    @State private var points: [Point] = []
    @State private var cv = false
    @State private var player: AVAudioPlayer?

    init(engines: [AuthorEngine], initial: AuthorEngine, runtime: String, workspace: URL) {
        self.engines = engines
        self.runtime = runtime
        self.workspace = workspace
        _draft = State(initialValue: AuthorDraft(engine: initial))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Image(systemName: "square.stack.3d.up")
                Text("APP MAKER / CARTRIDGE STUDIO").font(.system(.headline, design: .monospaced))
                    .lineLimit(2)
                Spacer()
                Text("V2").foregroundStyle(.secondary)
            }
            ScrollView([.horizontal, .vertical]) {
                VStack(alignment: .leading, spacing: 14) {
                    switch page {
                    case 0: identity
                    case 1: parameters
                    case 2: actions
                    case 4: artwork
                    case 5: dspProgram
                    case 6: AuthorAssetEditor(runtime: runtime, draft: $draft, busy: $busy, message: $message)
                    default: review
                    }
                }.frame(width: 496, alignment: .leading)
            }.disabled(busy)
            Text(message).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            if busy { ProgressView().controlSize(.small) }
            ScrollView(.horizontal, showsIndicators: true) {
                Picker("Page", selection: $page) {
                    Text("IDENTITY").tag(0)
                    Text("PAGES & CONTROLS").tag(1)
                    Text("ACTIONS").tag(2)
                    Text("ARTWORK").tag(4)
                    if draft.engine.id == "program_stereo" { Text("DSP").tag(5) }
                    if !AuthorAsset.headers(draft.engine.id).isEmpty { Text("ASSETS").tag(6) }
                    Text("TEST & EXPORT").tag(3)
                }.pickerStyle(.segmented).fixedSize(horizontal: true, vertical: false)
            }.disabled(busy)
            ScrollView(.horizontal, showsIndicators: true) {
                HStack {
                    Button("CLOSE") { player?.stop(); dismiss() }.disabled(busy)
                    Button("OPEN SOURCE") { openSource() }.disabled(busy)
                    Button("STOP SOUND") { player?.stop(); player = nil }
                    Button("CHECK") { run("check") }.disabled(busy || draft.source() == nil)
                    Button("AUDITION") { run("audition") }.disabled(busy || draft.source() == nil)
                    Button("EXPORT") { export() }
                        .buttonStyle(.borderedProminent).disabled(busy || draft.source() == nil)
                }.font(.system(size: 12, design: .monospaced))
                    .fixedSize(horizontal: true, vertical: false)
            }
        }
        .padding(12)
        .frame(width: 520, height: 460, alignment: .topLeading)
        .background(Color.black)
        .preferredColorScheme(.dark)
        .interactiveDismissDisabled(busy)
        .onDisappear { player?.stop() }
    }

    private var identity: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("CARTRIDGE IDENTITY").font(.headline)
            TextField("Application title", text: $draft.title)
            TextField("Package ID (lowercase, underscores)", text: $draft.id)
            HStack {
                Text("Release")
                TextField("Version", value: $draft.release, format: .number.grouping(.never))
                    .frame(width: 100)
            }
            LibraryPicker(label: "Trusted engine", choices: engines.map { e in
                LibraryChoice(value: e.id, title: e.title, path: LibraryIndex.engine(e.id),
                              detail: e.id + " / schema " + e.version,
                              historyKey: "engine:" + e.id + "@" + e.version)
            }, selection: Binding<String?>(
                get: { draft.engine.id },
                set: { id in
                    if let id, id != draft.engine.id, let engine = engines.first(where: { $0.id == id }) {
                        draft.select(engine)
                        points = []
                        message = "Engine changed. Pages, defaults, assets and actions reset."
                    }
                }
            ), allowsClear: false)
            Picker("Launcher icon", selection: $draft.icon) {
                Label("Synth", systemImage: "waveform").tag("synth")
                Label("Envelope", systemImage: "waveform.path").tag("envelope")
                Label("Delay", systemImage: "repeat").tag("delay")
                Label("Reverb", systemImage: "water.waves").tag("reverb")
            }
            Picker("Palette", selection: Binding(get: { draft.theme ?? "" }, set: { draft.theme = $0.isEmpty ? nil : $0 })) {
                Text("Host default").tag("")
                ForEach(CartridgePages.themes, id: \.self) { theme in
                    Label(theme.capitalized, systemImage: "circle.fill")
                        .foregroundStyle(CartridgePalette.accent(theme)).tag(theme)
                }
            }
            Text("Changing engines resets control pages, actions and DSP. Program Stereo accepts bounded ROVE-DSP source. Other engines retain their trusted implementations.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var dspProgram: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("EXECUTABLE DSP / ROVE-DSP 1").font(.headline)
            Text("Eight registers (0/1 stereo input), four scalar state cells and four normalized parameters. Maximum 64 operations. Rust validates all instructions during CHECK, AUDITION and EXPORT.")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Button("PASSTHROUGH") { draft.programText = "ROVE-DSP 1\ncopy 0 0\nout 0 1" }
                Button("GAIN") { draft.programText = "ROVE-DSP 1\nparam 2 0\nmul 0 0 2\nmul 1 1 2\nout 0 1" }
                Button("STEREO MEMORY") {
                    draft.programText = "ROVE-DSP 1\nparam 2 0\nload 3 0\nload 4 1\nmul 3 3 2\nmul 4 4 2\nconst 5 0.5\nmul 0 0 5\nmul 1 1 5\nadd 0 0 3\nadd 1 1 4\nstore 0 0\nstore 1 1\nout 0 1"
                }
            }
            TextEditor(text: $draft.programText).font(.system(size: 13, design: .monospaced))
                .frame(minHeight: 260).border(Color(white: 0.25))
            Text("No branches, loops, host calls, native code or device access. Export creates a versioned program cartridge, not an installed application.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var artwork: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("VECTOR ARTWORK / 1000 × 1000").font(.headline)
            Text("One shape per line: rect or ellipse x y width height RRGGBB; line x1 y1 x2 y2 RRGGBB; bar x y width height RRGGBB control; meter x y width height RRGGBB peak|rms|fft:0…512; pulse x y width height RRGGBB period_ms (1000–10000); bitmap x y width height followed by 1536 RGB hex digits.")
                .font(.caption).foregroundStyle(.secondary)
            ScrollView(.horizontal, showsIndicators: true) {
            HStack {
                Button("RECT") { addShape("rect 100 100 800 800 263f52") }
                Button("ELLIPSE") { addShape("ellipse 200 200 600 600 80caff") }
                Button("LINE") { addShape("line 100 500 900 500 ffffff") }
                Button("CONTROL BAR") {
                    if let key = draft.engine.parameters.first?.id {
                        addShape("bar 150 800 700 40 80caff " + key)
                    }
                }.disabled(draft.engine.parameters.isEmpty)
                Button("METER") { addShape("meter 150 870 700 40 80caff peak") }
                Button("PULSE") { addShape("pulse 250 250 500 500 80caff 2000") }
                Button("PIXEL ART") {
                    let pixels = (0..<256).map { index in
                        ((index / 16 + index % 16) % 2 == 0) ? "80caff" : "102030"
                    }.joined()
                    addShape("bitmap 100 100 800 800 " + pixels)
                }
                Button("CLEAR") { draft.artworkText = "" }
            }.font(.system(size: 11, design: .monospaced))
                .fixedSize(horizontal: true, vertical: false)
            }
            TextEditor(text: $draft.artworkText).font(.system(size: 12, design: .monospaced))
                .frame(minHeight: 140).border(Color(white: 0.25))
            if let shapes = ArtShape.scene(draft.artworkText, keys: Set(draft.engine.parameters.map(\.id))) {
                Text("\(shapes.count)/32 shapes • preview (audio meters silent until installed and played live)").font(.caption)
                ArtworkCanvas(shapes: shapes, values: draft.values).frame(height: 200)
            } else {
                Text("Invalid scene. Check coordinate bounds, six-digit colors, control IDs and the 32-shape limit.")
                    .foregroundStyle(.orange).font(.caption)
            }
        }
    }

    private func addShape(_ line: String) {
        guard let shapes = ArtShape.scene(draft.artworkText, keys: Set(draft.engine.parameters.map(\.id))),
              shapes.count < ArtShape.maximum else { return }
        let candidate = (shapes.map(\.source) + [line]).joined(separator: "\n")
        guard ArtShape.scene(candidate, keys: Set(draft.engine.parameters.map(\.id))) != nil else { return }
        draft.artworkText = candidate
    }

    private var parameters: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("CONTROL PAGES").font(.headline)
                Spacer()
                Button("ADD PAGE") { draft.addPage() }.disabled(draft.pages.count >= 16)
            }
            ForEach($draft.pages) { $p in
                HStack {
                    Text(p.id).font(.system(size: 10, design: .monospaced))
                    TextField("Page title", text: $p.title)
                    Button("REMOVE") { draft.removePage(p.id) }.disabled(draft.pages.count <= 1)
                }
            }
            Divider()
            ForEach(draft.engine.parameters) { p in
                VStack(alignment: .leading, spacing: 5) {
                    HStack {
                        Text(p.label)
                        Spacer()
                        Text(p.live ? "LIVE" : "PREPARE").font(.caption).foregroundStyle(.secondary)
                        Text(draft.values[p.id] ?? p.initial, format: .number.precision(.fractionLength(3))).monospacedDigit()
                    }
                    if draft.widgets[p.id] == "knob" {
                        CartridgeKnob(value: Binding(get: { draft.values[p.id] ?? p.initial },
                            set: { draft.values[p.id] = $0 }), label: p.label, accent: CartridgePalette.accent(draft.theme))
                    } else {
                        Slider(value: Binding(get: { draft.values[p.id] ?? p.initial },
                                              set: { draft.values[p.id] = $0 }), in: 0...1)
                            .tint(CartridgePalette.accent(draft.theme))
                    }
                    Picker("Widget", selection: Binding(
                        get: { draft.widgets[p.id] ?? "slider" },
                        set: { draft.widgets[p.id] = $0 }
                    )) {
                        Text("Slider").tag("slider")
                        Text("Rotary knob").tag("knob")
                    }.pickerStyle(.segmented)
                    Picker("Page", selection: Binding(get: { draft.assignments[p.id] ?? "main" },
                                                       set: { draft.assignments[p.id] = $0 })) {
                        ForEach(draft.pages) { page in Text(page.title).tag(page.id) }
                    }
                }.padding(9).background(Color(white: 0.07))
            }
            Text("Every control must belong to exactly one nonempty page. Values are normalized.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var actions: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("CARTRIDGE ACTIONS").font(.headline)
                Spacer()
                Button("ADD ACTION") { draft.addAction() }
                    .disabled(draft.actions.count >= 32 || !draft.engine.parameters.contains(where: { $0.live }))
            }
            ForEach($draft.actions) { $action in
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        TextField("Action title", text: $action.title)
                        Button("DELETE") { draft.actions.removeAll { $0.id == action.id } }
                    }
                    ForEach($action.steps) { $step in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Picker("Operation", selection: Binding(
                                    get: { step.operation },
                                    set: { op in
                                        step.operation = op
                                        step.value = min(op.range.upperBound, max(op.range.lowerBound, step.value))
                                    }
                                )) {
                                    ForEach(AuthorOperation.allCases) { op in Text(op.rawValue).tag(op) }
                                }
                                LibraryPicker(label: "Control", choices: draft.engine.parameters.filter { $0.live }.map { p in
                                    LibraryChoice(value: p.id, title: p.label, path: [LibraryIndex.parameter(p.id)],
                                                  detail: p.id, historyKey: "control:" + draft.engine.id + "@" + draft.engine.version + ":" + p.id)
                                }, selection: $step.control.librarySelection, allowsClear: false)
                                Button("−") { action.steps.removeAll { $0.id == step.id } }
                                    .disabled(action.steps.count <= 1)
                            }
                            HStack {
                                Slider(value: $step.value, in: step.operation.range)
                                Text(step.value, format: .number.precision(.fractionLength(3))).monospacedDigit()
                            }
                        }
                    }
                    Button("ADD STEP") {
                        if let p = draft.engine.parameters.first(where: { $0.live }) {
                            action.steps.append(AuthorStep(control: p.id))
                        }
                    }.disabled(action.steps.count >= 16)
                }.padding(10).background(Color(white: 0.07))
            }
            Text("Actions are sequential normalized set/add/scale instructions. Only live controls are available.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var review: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("INDEPENDENT TEST / EXPORT").font(.headline)
            if let source = draft.source() {
                Text(source).font(.system(size: 11, design: .monospaced)).textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(10).background(Color(white: 0.07))
                Button("SAVE SOURCE COPY") { saveSource(source) }
            } else {
                Text("Invalid draft. Check identity, nonempty pages and action steps.").foregroundStyle(.orange)
            }
            if !points.isEmpty {
                Waveform(points: points, cv: cv).frame(height: 180)
            }
            Text("Export always repeats the Rust validation and isolated smoke test. No package is installed automatically.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func destination(_ suffix: String, folder: String) throws -> URL? {
        let directory = workspace.appendingPathComponent(folder, isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let panel = NSSavePanel()
        panel.directoryURL = directory
        panel.nameFieldStringValue = draft.id + "." + suffix
        panel.message = "Create a new file without overwriting"
        guard panel.runModal() == .OK, var url = panel.url else { return nil }
        if url.pathExtension != suffix { url.appendPathExtension(suffix) }
        return url
    }

    private func openSource() {
        do {
            let folder = workspace.appendingPathComponent("sources", isDirectory: true)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let panel = NSOpenPanel()
            panel.directoryURL = folder
            panel.canChooseDirectories = false
            panel.allowsMultipleSelection = false
            panel.message = "Open a validated source copy; replaces current draft after confirmation"
            guard panel.runModal() == .OK, let url = panel.url else { return }
            guard url.pathExtension == "rovesrc" else { throw HostError(message: "Choose a .rovesrc file") }
            let rows = try AuthorRunner.invoke(runtime: runtime, args: ["inspect", url.path])
            guard let candidate = AuthorDraft.reopen(rows, engines: engines) else {
                throw HostError(message: "Source cannot be represented by this editor")
            }
            let alert = NSAlert()
            alert.messageText = "Replace current draft?"
            alert.informativeText = "Save a source copy first if you need to keep your current edits."
            alert.addButton(withTitle: "Open")
            alert.addButton(withTitle: "Cancel")
            guard alert.runModal() == .alertFirstButtonReturn else { return }
            player?.stop()
            player = nil
            draft = candidate
            points = []
            page = 0
            message = "Opened " + url.lastPathComponent
        } catch { message = error.localizedDescription }
    }

    private func saveSource(_ source: String) {
        do {
            guard let url = try destination("rovesrc", folder: "sources") else { return }
            try Data(source.utf8).write(to: url, options: .withoutOverwriting)
            message = "Source saved: " + url.lastPathComponent
        } catch { message = error.localizedDescription }
    }

    private func export() {
        do {
            guard let url = try destination("roveapp", folder: "exports") else { return }
            run("export", output: url)
        } catch { message = error.localizedDescription }
    }

    private func run(_ command: String, output: URL? = nil) {
        guard !busy, let source = draft.source() else { return }
        player?.stop()
        player = nil
        busy = true
        page = 3
        points = []
        message = "Running independent " + command + "…"
        let executable = runtime
        Task { @MainActor in
            let result = await Task.detached(priority: .userInitiated) {
                Result { try AuthorRunner.run(runtime: executable, source: source, command: command, output: output) }
            }.value
            busy = false
            do {
                let report = try result.get()
                if command == "audition" {
                    guard let head = report.rows.first, head.count == 2, head[0] == "domain",
                          ["cv", "audio"].contains(head[1]), report.rows.count == 251 else {
                        throw HostError(message: "Invalid audition response")
                    }
                    var samples: [Point] = []
                    for row in report.rows.dropFirst() {
                        guard row.count == 3, row[0] == "point", let lo = Double(row[1]),
                              let hi = Double(row[2]), lo.isFinite, hi.isFinite, lo <= hi else {
                            throw HostError(message: "Invalid waveform")
                        }
                        samples.append(Point(low: lo, high: hi))
                    }
                    cv = head[1] == "cv"
                    points = samples
                    if !cv, let audio = report.audio {
                        let sound = try AVAudioPlayer(data: audio)
                        guard sound.prepareToPlay(), sound.play() else { throw HostError(message: "Cannot play preview") }
                        player = sound
                    }
                    message = cv ? "Actual envelope CV render" : "Playing isolated two-second render"
                } else {
                    guard let row = report.rows.first, row.count == 6, row[0] == "tested" else {
                        throw HostError(message: "Invalid check response")
                    }
                    message = "PASS • \(row[1]) frames • \(row[5]) actions • peak \(row[3]) • RMS \(row[4])"
                    if let output { message += " • exported " + output.lastPathComponent }
                }
            } catch { message = error.localizedDescription }
        }
    }
}
