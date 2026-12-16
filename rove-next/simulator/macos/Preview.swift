import AppKit
import AVFoundation
import SwiftUI

// The host selects the sibling media directory for this lab, never a package.
func runtimeEnvironment(store: String? = nil) -> [String: String] {
    var environment = ProcessInfo.processInfo.environment
    let args = CommandLine.arguments
    let selected = store ?? (args.count > 2 ? args[2] : "")
    if !selected.isEmpty {
        environment["ROVE_MEDIA_STORE"] = URL(fileURLWithPath: selected)
            .deletingLastPathComponent().appendingPathComponent("media").path
    } else {
        environment.removeValue(forKey: "ROVE_MEDIA_STORE")
    }
    return environment
}

struct Tile {
    let id: String
    let release: String
    let title: String
    let icon: String
    let engine: String

    var releaseKey: String { "\(id)@\(release)" }

    var symbol: String {
        switch icon {
        case "Synth": return "waveform"
        case "Envelope": return "waveform.path"
        case "Delay": return "repeat"
        default: return "water.waves"
        }
    }
}

struct RackModule: Identifiable {
    let id: String
    let title: String
    var engine: String? = nil
}

struct Control: Identifiable {
    let id: String
    let label: String
    let unit: String
    var normalized: Double
    let low: Double
    let high: Double
    let logScale: Bool

    var integerRange: IntegerControlRange? {
        guard unit == "index", !logScale, low.isFinite, high.isFinite,
              low >= -1, high <= 99, high > low,
              low.rounded() == low, high.rounded() == high else { return nil }
        return IntegerControlRange(low: Int(low), high: Int(high))
    }

    var display: String {
        if let integerRange { return integerRange.display(normalized) }
        let value = logScale ? exp(log(low) + (log(high) - log(low)) * normalized)
            : low + (high - low) * normalized
        return String(format: "%.3g", value) + " " + unit
    }
}

struct Point {
    let low: Double
    let high: Double
}

struct HostError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

@MainActor
final class PreviewModel: ObservableObject {
    @Published var tiles: [Tile] = []
    @Published var selected: Tile?
    @Published var builderPackages: [RackPackage] = []
    @Published var builderOpen = false
    @Published var authorOpen = false
    @Published var sessionOpen = false
    var sessionStore: String { store }
    @Published var authorEngines: [AuthorEngine] = []
    var authorRuntime: String { runtime }
    var authorWorkspace: URL {
        URL(fileURLWithPath: store).deletingLastPathComponent().appendingPathComponent("app-maker", isDirectory: true)
    }

    func openAuthor() {
        stop()
        do {
            let rows = try AuthorRunner.invoke(runtime: runtime, args: ["catalog"])
            guard let engines = AuthorEngine.parse(rows) else { throw HostError(message: "Invalid author catalog") }
            authorEngines = engines
            authorOpen = true
        } catch { status = error.localizedDescription }
    }
    @Published var rackModule = "0"
    @Published var rackModules: [RackModule] = []
    @Published var rackRoutes: [String] = []
    var superMode: Bool { selected?.engine == "super" || selected?.engine == "super_plaits" }
    @Published var plaitsOpen = false
    @Published var plaitsSlots: [RackModule] = []
    var rackMode: Bool { selected?.engine == "rack" || selected?.engine == "arrangement" || superMode }
    private var superTargets: [String: [String]] = [:]
    private var controlGeneration = UUID()

    func controlBinding(_ index: Int) -> Binding<Double> {
        guard controls.indices.contains(index) else { return .constant(0) }
        let key = controls[index].id
        let generation = controlGeneration
        return Binding(get: {
            guard self.controlGeneration == generation else { return 0 }
            return self.controls.first(where: { $0.id == key })?.normalized ?? 0
        }, set: { value in
            guard self.controlGeneration == generation, value.isFinite,
                  (0...1).contains(value),
                  let slot = self.controls.firstIndex(where: { $0.id == key }) else { return }
            self.controls[slot].normalized = value
            if self.superMode {
                for target in self.superTargets[key] ?? [] {
                    if let slot = self.controls.firstIndex(where: { $0.id == target }) {
                        self.controls[slot].normalized = value
                    }
                }
                // Readback reflects the first destination; mixed macros are
                // indicated separately. Only real targets enter the wire.
                for (macro, targets) in self.superTargets {
                    if let first = targets.first,
                       let value = self.controls.first(where: { $0.id == first })?.normalized,
                       let slot = self.controls.firstIndex(where: { $0.id == macro }) {
                        self.controls[slot].normalized = value
                    }
                }
            }
        })
    }

    func controlDisplay(_ index: Int) -> String {
        guard controls.indices.contains(index) else { return "—" }
        let control = controls[index]
        if superMode, let targets = superTargets[control.id],
           targets.contains(where: { key in
               controls.first(where: { $0.id == key }).map {
                   abs($0.normalized - control.normalized) > 0.00001
               } ?? true
           }) {
            return "MIXED"
        }
        return control.display
    }
    @Published var controls: [Control] = []
    @Published var cartridgePages = CartridgePages()
    @Published var activePage = ""
    @Published var actionBusy = false
    private var actionToken: UUID?
    var visibleControls: [String] {
        if rackMode && !superMode { return controls.filter { $0.id.hasPrefix("\(rackModule).") }.map(\.id) }
        if let page = cartridgePages.pages.first(where: { $0.id == activePage }) {
            return page.controls
        }
        return controls.map(\.id)
    }
    @Published var points: [Point] = []
    @Published var spectrum: [Double] = []
    @Published var artTelemetry = ArtTelemetry()
    @Published var showSpectrum = false
    @Published var domain = "audio"
    @Published var note = 69
    @Published private var performance = PerformanceState()
    @Published var midiSources: [MidiSource] = []
    @Published var midiSelection: UInt32 = 0
    @Published var keyboardEnabled = true
    var held: Set<Int> { Set(performance.notes.keys) }
    @Published var live = false
    @Published var status = "Select an installed cartridge"
    @Published var peak = "—"
    @Published var rms = "—"

    private let runtime: String
    private let store: String
    private var player: AVAudioPlayer?
    private var stream: LiveAudio?
    private var midi: MidiInput?
    private var keyboardMonitor: Any?

    init() {
        let args = CommandLine.arguments
        runtime = args.count > 1 ? args[1] : ""
        store = args.count > 2 ? args[2] : ""
    }

    private func run(_ args: [String]) throws -> [[String]] {
        guard !runtime.isEmpty, !store.isEmpty else {
            throw HostError(message: "Start using run.sh.")
        }
        return try Self.invoke(runtime: runtime, args: args)
    }

    nonisolated static func invoke(runtime: String, args: [String]) throws -> [[String]] {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: runtime)
        process.arguments = args
        process.environment = runtimeEnvironment()
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        try process.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let text = String(decoding: data, as: UTF8.self)
        guard process.terminationStatus == 0 else {
            throw HostError(message: text.trimmingCharacters(in: .whitespacesAndNewlines))
        }
        return text.split(separator: "\n").map {
            $0.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        }
    }

    func refresh() {
        do {
            tiles = try run(["preview", "catalog-all", store]).compactMap { row in
                guard row.count == 6, row[0] == "tile" else { return nil }
                return Tile(id: row[1], release: row[2], title: row[3], icon: row[4], engine: row[5])
            }
            status = "\(tiles.count) installed cartridges"
        } catch { status = error.localizedDescription }
    }

    func select(_ tile: Tile) {
        do {
            let args: [String]
            switch tile.engine {
            case "super": args = ["super", "describe", store]
            case "super_plaits": args = ["super", "plaits-describe", store, tile.id]
            case "rack": args = ["preview", "rack-describe", store]
            case "arrangement": args = ["arrangement", "describe", store, tile.id]
            default: args = ["preview", "describe", store, tile.id, tile.release]
            }
            let rows = try run(args)
            let nextControls: [Control] = rows.compactMap { row in
                guard row.count == 9, row[0] == "control",
                      let normalized = Double(row[5]), let low = Double(row[6]),
                      let high = Double(row[7]) else { return nil }
                return Control(id: row[1], label: row[2], unit: row[3], normalized: normalized,
                               low: low, high: high, logScale: row[8] == "Logarithmic")
            }
            guard let first = rows.first, first.count == 2, first[0] == "domain" else {
                throw HostError(message: "Invalid preview descriptor")
            }
            var layout = CartridgePages()
            var targets: [String: [String]] = [:]
            if tile.engine == "super" {
                let keys = Set(nextControls.map(\.id))
                for row in rows where row.first == "macro-target" {
                    guard row.count == 3, row[1].hasPrefix("macro."),
                          keys.contains(row[1]), keys.contains(row[2]),
                          !row[2].hasPrefix("macro."),
                          !(targets[row[1]] ?? []).contains(row[2]) else {
                        throw HostError(message: "Invalid Super Synth macro mapping")
                    }
                    targets[row[1], default: []].append(row[2])
                }
                let expectedMacros = Set((0..<8).map { "macro.\($0)" })
                guard keys.count == nextControls.count,
                      Set(targets.keys) == expectedMacros,
                      targets["macro.7"] == ["master.level"],
                      nextControls.allSatisfy({ control in
                          control.normalized.isFinite && (0...1).contains(control.normalized)
                              && control.low.isFinite && control.high.isFinite
                              && control.low < control.high
                              && (!control.logScale || control.low > 0)
                      }) else {
                    throw HostError(message: "Incomplete Super Synth descriptor")
                }
                layout.theme = "mint"
                let groups = [("macro", "Macros"), ("0", "Modal"), ("1", "Phase"),
                              ("2", "String"), ("3", "Texture"), ("4", "Morph"),
                              ("5", "Spectral"), ("6", "Envelope")]
                for (prefix, title) in groups {
                    let members = nextControls.filter { $0.id.hasPrefix(prefix + ".") }.map(\.id)
                    guard !members.isEmpty else { throw HostError(message: "Missing Super Synth page") }
                    layout.pages.append(CartridgePage(id: prefix, title: title, controls: members))
                    for key in members where !key.hasSuffix(".enabled") {
                        layout.widgets[key] = "knob"
                    }
                }
            } else if tile.engine == "super_plaits" {
                let keys = Set(nextControls.map(\.id))
                guard !keys.isEmpty, keys.count == nextControls.count,
                      nextControls.allSatisfy({ $0.normalized.isFinite && (0...1).contains($0.normalized)
                          && $0.low.isFinite && $0.high.isFinite && $0.low < $0.high
                          && (!$0.logScale || $0.low > 0) }) else {
                    throw HostError(message: "Invalid selectable Super Synth controls")
                }
                layout.theme = "mint"
                var assigned = Set<String>()
                var pageIDs = Set<String>()
                for row in rows where row.first == "page" {
                    guard row.count == 3, pageIDs.insert(row[1]).inserted else {
                        throw HostError(message: "Invalid layer page")
                    }
                    let members = nextControls.filter { $0.id.hasPrefix(row[1] + ".") }.map(\.id)
                    guard !members.isEmpty else { throw HostError(message: "Empty layer page") }
                    assigned.formUnion(members)
                    layout.pages.append(CartridgePage(id: row[1], title: row[2], controls: members))
                    for key in members where !key.hasSuffix(".enabled") { layout.widgets[key] = "knob" }
                }
                guard assigned == keys else { throw HostError(message: "Incomplete layer pages") }
            } else if tile.engine != "rack" && tile.engine != "arrangement" {
                let uiRows = try run(["preview", "ui", store, tile.id, tile.release])
                guard let parsed = CartridgePages.parse(uiRows, keys: nextControls.map(\.id)) else {
                    throw HostError(message: "Invalid cartridge UI contract")
                }
                layout = parsed
            }
            stop()
            controlGeneration = UUID()
            selected = tile
            cartridgePages = layout
            superTargets = targets
            activePage = layout.pages.first?.id ?? ""
            if tile.engine == "rack" {
                rackModules = ["Synth", "ADSR", "Delay", "Reverb"].enumerated().map {
                    RackModule(id: String($0.offset), title: $0.element)
                }
                rackRoutes = ["1.envelope → 0.gain × 1", "0 → 2", "2 → 3", "3 → OUTPUT"]
            } else if tile.engine == "arrangement" {
                rackModules = rows.compactMap { row in
                    guard row.count == 5, row[0] == "module" else { return nil }
                    return RackModule(id: row[1], title: row[4])
                }
                rackRoutes = rows.compactMap { row in
                    switch row.first {
                    case "audio" where row.count == 4:
                        return "\(row[1]) → \(row[2])" + (row[3] == "1" ? " / z⁻¹" : "")
                    case "cv" where row.count == 6:
                        return "\(row[1]).\(row[2]) → \(row[3]).\(row[4])" + (row[5] == "1" ? " / z⁻¹" : "")
                    case "mod" where row.count == 6:
                        return "\(row[1]).\(row[2]) → \(row[3]).\(row[4]) × \(row[5])"
                    case "out" where row.count == 2:
                        return "\(row[1]) → OUTPUT"
                    default: return nil
                    }
                }
            } else {
                rackModules = []
                rackRoutes = []
            }
            rackModule = rackModules.first?.id ?? "0"
            domain = first[1]
            controls = nextControls
            points = []
            spectrum = []
            showSpectrum = false
            peak = "—"
            rms = "—"
            status = "Ready — adjust controls and audition"
        } catch { status = error.localizedDescription }
    }

    func openSuperSynth() {
        select(Tile(id: "super", release: "1", title: "ROVE Super Synth", icon: "Synth", engine: "super"))
    }

    func choosePlaits() {
        do {
            let rows = try run(["super", "slots"])
            let slots = rows.compactMap { row -> RackModule? in
                guard row.count == 4, row[0] == "slot" else { return nil }
                return RackModule(id: row[1], title: row[3], engine: row[2])
            }
            guard slots.count == 24, Set(slots.map(\.id)) == Set((0..<24).map(String.init)) else {
                throw HostError(message: "Invalid Plaits slot catalog")
            }
            plaitsSlots = slots
            plaitsOpen = true
        } catch { status = error.localizedDescription }
    }

    func openPlaits(_ slots: [String]) {
        guard (1...3).contains(slots.count), slots.allSatisfy({ slot in
            plaitsSlots.contains(where: { $0.id == slot })
        }) else { return }
        select(Tile(id: slots.joined(separator: ","), release: "1",
                    title: "ROVE Super Synth / Layers", icon: "Synth", engine: "super_plaits"))
        plaitsOpen = false
    }

    func openRack() {
        select(Tile(id: "rack", release: "1", title: "Four-cartridge rack", icon: "Synth", engine: "rack"))
    }

    func newArrangement() {
        stop()
        do {
            let rows = try run(["arrangement", "catalog", store])
            guard let packages = RackPackage.parse(rows), !packages.isEmpty else {
                throw HostError(message: "No valid installed cartridge releases")
            }
            builderPackages = packages
            builderOpen = true
        } catch { status = error.localizedDescription }
    }

    func publishArrangement(_ operations: [String]) -> String? {
        do {
            let folder = URL(fileURLWithPath: store).deletingLastPathComponent()
                .appendingPathComponent("arrangements", isDirectory: true)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let panel = NSSavePanel()
            panel.directoryURL = folder
            panel.nameFieldStringValue = "new-rack.rovearr"
            panel.message = "Save a new validated arrangement"
            guard panel.runModal() == .OK, var url = panel.url else { return "Save cancelled; draft retained." }
            if url.pathExtension != "rovearr" { url.appendPathExtension("rovearr") }
            _ = try run(["arrangement", "build", store, url.path] + operations)
            select(Tile(id: url.path, release: "1", title: url.deletingPathExtension().lastPathComponent,
                        icon: "Synth", engine: "arrangement"))
            return selected?.id == url.path ? nil : "Saved but could not open: " + status
        } catch {
            status = error.localizedDescription
            return status
        }
    }

    func openArrangement() {
        stop()
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.message = "Open a version-pinned ROVE arrangement"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        guard url.pathExtension == "rovearr" else {
            status = "Choose a .rovearr arrangement"
            return
        }
        select(Tile(id: url.path, release: "1", title: url.deletingPathExtension().lastPathComponent,
                    icon: "Synth", engine: "arrangement"))
    }

    func saveArrangement() {
        guard rackMode, !superMode, let tile = selected else { return }
        stop()
        do {
            let folder = URL(fileURLWithPath: store).deletingLastPathComponent()
                .appendingPathComponent("arrangements", isDirectory: true)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let panel = NSSavePanel()
            panel.directoryURL = folder
            panel.nameFieldStringValue = "my-rack.rovearr"
            panel.message = "Save a new arrangement with all current module settings"
            guard panel.runModal() == .OK, var url = panel.url else { return }
            if url.pathExtension != "rovearr" { url.appendPathExtension("rovearr") }
            var args: [String]
            if tile.engine == "rack" {
                args = ["arrangement", "build", store, url.path,
                        "add:reference_poly:1", "add:adsr:1", "add:stereo_delay:1", "add:stereo_reverb:1",
                        "set:0:gain:0", "audio:0:2:0", "audio:2:3:0",
                        "mod:1:envelope:0:gain:1", "out:3"]
            } else {
                args = ["arrangement", "edit", store, tile.id, url.path]
            }
            for control in controls {
                let key = control.id.split(separator: ".", maxSplits: 1)
                guard key.count == 2 else { throw HostError(message: "Invalid arrangement control") }
                args.append("set:\(key[0]):\(key[1]):\(control.normalized)")
            }
            _ = try run(args)
            status = "Arrangement saved: \(url.lastPathComponent)"
        } catch { status = error.localizedDescription }
    }

    func home() {
        stop()
        selected = nil
        cartridgePages = CartridgePages()
        activePage = ""
        points = []
        spectrum = []
        refresh()
    }

    func reset() {
        if let tile = selected { select(tile) }
    }

    func stop() {
        actionToken = nil
        actionBusy = false
        stream?.stop()
        stream = nil
        performance.clearAll()
        live = false
        artTelemetry = ArtTelemetry()
        player?.stop()
        player = nil
    }

    func startLive() {
        guard let tile = selected else { return }
        stop()
        do {
            let session = try LiveAudio(runtime: runtime, store: store, tile: tile, cv: domain == "cv",
                command: { [weak self] in
                    guard let self else { return "block2 -" }
                    let keys = self.performance.snapshot
                    let values = self.controls.filter { !self.superMode || !$0.id.hasPrefix("macro.") }
                        .map { "\($0.id)=\($0.normalized)" }.joined(separator: " ")
                    return "block2 " + keys + " " + values
                },
                report: { [weak self] points, peak, rms, spectrum in
                    if let self {
                        let time = self.artTelemetry.milliseconds + 1024.0 / 48.0
                        self.artTelemetry = ArtTelemetry(peak: peak, rms: rms, spectrum: spectrum, milliseconds: time)
                    }
                    self?.spectrum = spectrum
                    self?.points = points
                    self?.peak = String(format: "%.3f", peak)
                    self?.rms = String(format: "%.3f", rms)
                },
                failure: { [weak self] error in
                    self?.stop()
                    self?.status = error
                })
            stream = session
            live = true
            status = rackMode ? "Rack running • change module views without stopping audio" : "Live preview • tap pads to hold/release • edits apply during playback"
        } catch {
            status = error.localizedDescription
        }
    }

    func executeAction(_ action: CartridgeAction) {
        guard !rackMode, !actionBusy, let tile = selected,
              cartridgePages.actions.contains(where: { $0.id == action.id }) else { return }
        let snapshot = controls.map { "\($0.id)=\($0.normalized)" }
        let args = ["preview", "action", store, tile.id, tile.release, action.id] + snapshot
        let runtime = self.runtime
        let token = UUID()
        actionToken = token
        actionBusy = true
        // Bounded control program runs off the UI and audio scheduling thread.
        // Never apply a stale result after navigation or a competing manual edit.
        Task { @MainActor [weak self] in
            let result = await Task.detached(priority: .userInitiated) {
                Result { try Self.invoke(runtime: runtime, args: args) }
            }.value
            guard let self, self.actionToken == token else { return }
            self.actionToken = nil
            self.actionBusy = false
            guard self.controls.map({ "\($0.id)=\($0.normalized)" }) == snapshot else {
                self.status = "Action cancelled because controls changed"
                return
            }
            do {
                let rows = try result.get()
                guard let changes = CartridgePages.changes(rows, keys: self.controls.map(\.id)) else {
                    throw HostError(message: "Invalid cartridge action response")
                }
                var candidate = self.controls
                for index in candidate.indices {
                    if let value = changes[candidate[index].id] { candidate[index].normalized = value }
                }
                self.controls = candidate
                self.status = "Action: \(action.title)"
            } catch { self.status = error.localizedDescription }
        }
    }

    func togglePad(_ key: Int) {
        if !live { startLive() }
        guard live else { return }
        performance.togglePad(key)
    }

    func releaseAll() { performance.clearAll() }

    func releaseKeyboard() { performance.clearKeyboard() }

    func installInputs() {
        if midi == nil {
            do {
                midi = try MidiInput(receive: { [weak self] words in
                    guard let self, self.live else { return }
                    if words == [UInt32.max] {
                        self.performance.clearMidi()
                        self.status = "MIDI overflow — MIDI notes released"
                    } else {
                        for word in words { self.performance.accept(word) }
                    }
                }, disconnected: { [weak self] in
                    self?.performance.clearMidi()
                    self?.midiSelection = 0
                })
            } catch { status = error.localizedDescription }
        }
        refreshMidi()
        if keyboardMonitor == nil {
            keyboardMonitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp]) { [weak self] event in
                let consumed = MainActor.assumeIsolated {
                    guard let self else { return false }
                    if event.type == .keyUp {
                        return self.performance.keyUp(event.keyCode)
                    }
                    guard self.live, self.keyboardEnabled, self.selected != nil,
                          event.window?.isKeyWindow == true,
                          !(event.window?.firstResponder is NSTextView),
                          event.modifierFlags.intersection([.command, .control, .option]).isEmpty else { return false }
                    return self.performance.keyDown(event.keyCode, base: self.note)
                }
                return consumed ? nil : event
            }
        }
    }

    func refreshMidi() {
        guard let midi else { return }
        let sources = midi.sources()
        if sources != midiSources { midiSources = sources }
        midi.checkConnection(sources)
    }

    func chooseMidi(_ source: UInt32) {
        do {
            guard let midi else { return }
            try midi.connect(source)
            midiSelection = source
            status = source == 0 ? "MIDI input disabled" : "MIDI connected — press LIVE to play"
        } catch { status = error.localizedDescription }
    }

    func removeInputs() {
        if let monitor = keyboardMonitor { NSEvent.removeMonitor(monitor) }
        keyboardMonitor = nil
        midi?.close()
        midi = nil
        performance.clearAll()
    }

    private func presetDirectory() throws -> URL {
        let path = URL(fileURLWithPath: store).deletingLastPathComponent()
            .appendingPathComponent("presets", isDirectory: true)
        try FileManager.default.createDirectory(at: path, withIntermediateDirectories: true)
        return path
    }

    func savePreset() {
        guard !rackMode, let tile = selected else { return }
        stop()
        do {
            let panel = NSSavePanel()
            panel.directoryURL = try presetDirectory()
            panel.nameFieldStringValue = "\(tile.id)-sound.rovepreset"
            panel.message = "Save a new preset for this exact cartridge release"
            guard panel.runModal() == .OK, var url = panel.url else { return }
            if url.pathExtension != "rovepreset" { url.appendPathExtension("rovepreset") }
            var args = ["preview", "save-preset", store, tile.id, tile.release, url.path]
            args += controls.map { "\($0.id)=\($0.normalized)" }
            _ = try run(args)
            status = "Preset saved: \(url.lastPathComponent)"
        } catch { status = error.localizedDescription }
    }

    func presetChoices() -> [LibraryChoice<URL>] {
        guard !rackMode, let tile = selected else { return [] }
        do {
            return try LibraryPresets.choices(directory: presetDirectory(), id: tile.id, release: tile.release)
        } catch { status = error.localizedDescription; return [] }
    }

    func loadPreset() {
        guard !rackMode, let tile = selected else { return }
        do {
            let panel = NSOpenPanel()
            panel.directoryURL = try presetDirectory()
            panel.canChooseDirectories = false
            panel.allowsMultipleSelection = false
            panel.message = "Load a compatible .rovepreset file"
            guard panel.runModal() == .OK, let url = panel.url else { return }
            applyPreset(url, releaseKey: tile.releaseKey)
        } catch { status = error.localizedDescription }
    }

    /// Apply exactly the bytes inspected and auditioned, not a second read
    /// of the mutable source file. Full runtime validation remains mandatory.
    func applyPresetSnapshot(_ snapshot: Data, title: String, releaseKey: String) {
        guard !rackMode, selected?.releaseKey == releaseKey,
              (1...65536).contains(snapshot.count) else { return }
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("rove-preset-load-" + UUID().uuidString)
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false,
                                                    attributes: [.posixPermissions: 0o700])
            defer { try? FileManager.default.removeItem(at: folder) }
            let copy = folder.appendingPathComponent("selected.rovepreset")
            try snapshot.write(to: copy, options: .withoutOverwriting)
            applyPreset(copy, releaseKey: releaseKey, displayName: title)
        } catch { status = error.localizedDescription }
    }

    func applyPreset(_ url: URL, releaseKey: String, displayName: String? = nil) {
        guard !rackMode, let tile = selected, tile.releaseKey == releaseKey else { return }
        do {
            guard url.pathExtension == "rovepreset" else {
                throw HostError(message: "Choose a .rovepreset file")
            }
            let rows = try run(["preview", "load-preset", store, tile.id, tile.release, url.path])
            guard rows.first == ["domain", domain], rows.count == controls.count + 1 else {
                throw HostError(message: "Preset descriptor mismatch")
            }
            var candidate = controls
            var seen = Set<String>()
            for row in rows.dropFirst() {
                guard row.count == 9, row[0] == "control",
                      let index = candidate.firstIndex(where: { $0.id == row[1] }),
                      seen.insert(row[1]).inserted,
                      let value = Double(row[5]), value.isFinite, (0...1).contains(value) else {
                    throw HostError(message: "Invalid preset controls")
                }
                candidate[index].normalized = value
            }
            stop()
            controls = candidate
            points = []
            spectrum = []
            status = "Preset loaded: \(displayName ?? url.lastPathComponent) — press LIVE to play"
        } catch { status = error.localizedDescription }
    }

    func importPackage() {
        stop()
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.message = "Install a cartridge into the isolated ROVE Next preview store"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        guard url.pathExtension == "roveapp" else {
            status = "Choose a .roveapp cartridge"
            return
        }
        do {
            _ = try run(["cartridge", "install", store, url.path])
            refresh()
        } catch { status = error.localizedDescription }
    }

    func audition() {
        guard !rackMode else { return }
        showSpectrum = false
        spectrum = []
        guard let tile = selected else { return }
        stop()
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("rove-preview-" + UUID().uuidString + ".wav")
        defer { try? FileManager.default.removeItem(at: url) }
        do {
            var args = ["preview", "render", store, tile.id, tile.release, String(note), url.path]
            args += controls.map { "\($0.id)=\($0.normalized)" }
            let rows = try run(args)
            guard let head = rows.first, head.count == 4, head[0] == "result",
                  let p = Double(head[2]), let r = Double(head[3]) else {
                throw HostError(message: "Invalid render response")
            }
            points = rows.compactMap { row in
                guard row.count == 3, row[0] == "point",
                      let low = Double(row[1]), let high = Double(row[2]) else { return nil }
                return Point(low: low, high: high)
            }
            peak = String(format: "%.3f", p)
            rms = String(format: "%.3f", r)
            if head[1] == "audio" {
                let audio = try AVAudioPlayer(data: Data(contentsOf: url))
                guard audio.prepareToPlay(), audio.play() else {
                    throw HostError(message: "Audio playback could not start")
                }
                player = audio
                status = "Playing actual DSP render • 2 seconds"
            } else {
                status = "Actual envelope CV • silent control signal"
            }
        } catch { status = error.localizedDescription }
    }
}

struct Waveform: View {
    let points: [Point]
    let cv: Bool

    var body: some View {
        Canvas { context, size in
            var grid = Path()
            for i in 0...4 {
                let y = size.height * CGFloat(i) / 4
                grid.move(to: CGPoint(x: 0, y: y))
                grid.addLine(to: CGPoint(x: size.width, y: y))
            }
            context.stroke(grid, with: .color(.white.opacity(0.13)), lineWidth: 1)
            guard !points.isEmpty else { return }
            func y(_ v: Double) -> CGFloat {
                let normalized = cv ? v : (v + 1) / 2
                return size.height * CGFloat(1 - min(1, max(0, normalized)))
            }
            var trace = Path()
            for (i, p) in points.enumerated() {
                let x = size.width * CGFloat(i) / CGFloat(max(1, points.count - 1))
                trace.move(to: CGPoint(x: x, y: y(p.low)))
                trace.addLine(to: CGPoint(x: x, y: y(p.high)))
            }
            context.stroke(trace, with: .color(Color(red: 0.60, green: 0.94, blue: 0.76)), lineWidth: 2)
        }
        .background(Color.black)
        .overlay(alignment: .topLeading) {
            Text(cv ? "ENVELOPE / CV" : "WAVEFORM / L")
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .foregroundStyle(.secondary).padding(10)
        }
        .frame(minHeight: 140)
    }
}

struct Root: View {
    @ObservedObject var model: PreviewModel
    @State private var presetsOpen = false
    @State private var presetChoices: [LibraryChoice<URL>] = []
    @State private var presetRelease = ""
    var accent: Color { CartridgePalette.accent(model.cartridgePages.theme) }

    var body: some View {
        GeometryReader { geo in
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    Text("R O V E").font(.system(size: 25, weight: .bold, design: .monospaced))
                    Text("OS / CARTRIDGE LAB").font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(.secondary)
                    Spacer()
                    Text("48 kHz  •  128").font(.system(size: 11, design: .monospaced))
                }
                Divider()
                if let tile = model.selected {
                    HStack {
                        Image(systemName: tile.symbol).foregroundStyle(accent)
                        Text(tile.title).font(.system(size: 25, weight: .semibold))
                        Spacer()
                        Text("v\(tile.release)").foregroundStyle(.secondary)
                    }
                    if geo.size.width > geo.size.height {
                        HStack(alignment: .top, spacing: 20) {
                            waveformPanel
                            controlPanel.frame(width: min(320, geo.size.width * 0.35))
                        }
                    } else {
                        waveformPanel
                        controlPanel
                    }
                } else {
                    Button { model.openSuperSynth() } label: {
                        HStack {
                            Image(systemName: "waveform.path.ecg")
                            Text("SUPER SYNTH").font(.system(.headline, design: .monospaced))
                            Spacer()
                            Image(systemName: "arrow.right")
                        }.padding(14).background(Color(white: 0.1))
                    }.buttonStyle(.plain)
                    Button("SUPER SYNTH / SELECTABLE LAYERS") { model.choosePlaits() }
                        .font(.system(.headline, design: .monospaced))
                    Button { model.openRack() } label: {
                        HStack {
                            Image(systemName: "square.grid.2x2")
                            Text("OPEN FOUR-CARTRIDGE RACK").font(.system(.headline, design: .monospaced))
                            Spacer()
                            Image(systemName: "arrow.right")
                        }.padding(14).background(Color(white: 0.1))
                    }.buttonStyle(.plain)
                    Button("PERSISTENT SESSION / MIXER") { model.stop(); model.sessionOpen = true }
                        .font(.system(.headline, design: .monospaced))
                    Button("APP MAKER / NEW CARTRIDGE") { model.openAuthor() }
                        .font(.system(.headline, design: .monospaced))
                    Button("NEW ARRANGEMENT") { model.newArrangement() }
                        .font(.system(.headline, design: .monospaced))
                    Button("OPEN SAVED ARRANGEMENT") { model.openArrangement() }
                        .font(.system(.headline, design: .monospaced))
                    ScrollView {
                        LibraryBrowser(choices: model.tiles.map { tile in
                            LibraryChoice(value: tile.releaseKey, title: tile.title,
                                          path: LibraryIndex.engine(tile.engine),
                                          detail: "v" + tile.release, historyKey: "cartridge:" + tile.releaseKey,
                                          preview: .cartridge(engine: tile.engine, symbol: tile.symbol, release: tile.release))
                        }) { key in
                            if let tile = model.tiles.first(where: { $0.releaseKey == key }) {
                                model.select(tile)
                            }
                        }
                    }
                }
                Spacer(minLength: 0)
                if model.selected != nil && !model.cartridgePages.pages.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(model.cartridgePages.pages) { page in
                                Button { model.activePage = page.id } label: {
                                    Text(page.title.uppercased())
                                        .font(.system(size: 12, weight: .semibold, design: .monospaced))
                                        .padding(.horizontal, 18).frame(minHeight: 40)
                                        .background(model.activePage == page.id ? accent.opacity(0.25) : Color(white: 0.1))
                                }.buttonStyle(.plain)
                            }
                        }
                    }
                }
                Text(model.status).font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(.secondary).lineLimit(2)
                Divider()
                HStack(spacing: 16) {
                    Button("HOME") { model.home() }
                    Button("INSTALL") { model.importPackage() }
                    Button("REFRESH") { model.refresh() }
                    Spacer()
                    if model.selected != nil {
                        Button("RESET") { model.reset() }
                        Button("STOP") { model.stop() }
                        Button(model.live ? "RELEASE ALL" : "LIVE") {
                            if model.live { model.releaseAll() }
                            else { model.startLive() }
                        }
                        if !model.rackMode {
                            Button(model.domain == "cv" ? "RUN GATE" : "AUDITION") { model.audition() }
                                .keyboardShortcut(.return)
                                .tint(accent)
                                .buttonStyle(.borderedProminent)
                        }
                    }
                }.font(.system(size: 12, weight: .medium, design: .monospaced))
            }
            .padding(22)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Color.black)
        .preferredColorScheme(.dark)
        .onAppear {
            NSLog("ROVE: root appeared")
            model.refresh()
            NSLog("ROVE: catalog loaded: %d cartridges", model.tiles.count)
            model.installInputs()
            NSLog("ROVE: input initialization returned")
        }
        .onReceive(Timer.publish(every: 1, on: .main, in: .common).autoconnect()) { _ in
            model.refreshMidi()
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didResignActiveNotification)) { _ in
            model.releaseKeyboard()
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didResignKeyNotification)) { _ in
            model.releaseKeyboard()
        }
        .sheet(isPresented: $model.plaitsOpen) {
            PlaitsLayerPicker(slots: model.plaitsSlots, launch: { model.openPlaits($0) })
        }
        .sheet(isPresented: $model.builderOpen) {
            RackBuilder(packages: model.builderPackages,
                        engineByRelease: Dictionary(model.tiles.map { ($0.releaseKey, $0.engine) },
                                                    uniquingKeysWith: { first, _ in first }),
                        publish: { model.publishArrangement($0) })
        }
        .sheet(isPresented: $model.authorOpen) {
            if let initial = model.authorEngines.first {
                AuthorEditor(engines: model.authorEngines, initial: initial,
                             runtime: model.authorRuntime, workspace: model.authorWorkspace)
                    .frame(width: 520, height: 460)
            }
        }
        .sheet(isPresented: $model.sessionOpen, onDismiss: { model.refresh() }) {
            SessionStudio(runtime: model.authorRuntime, store: model.sessionStore, tiles: model.tiles)
        }
        .onDisappear { model.stop(); model.removeInputs() }
    }

    var waveformPanel: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !model.cartridgePages.artwork.isEmpty {
                ArtworkCanvas(shapes: model.cartridgePages.artwork,
                              values: Dictionary(uniqueKeysWithValues: model.controls.map { ($0.id, $0.normalized) }),
                              telemetry: model.live ? model.artTelemetry : ArtTelemetry())
                    .frame(height: 112)
            }
            if model.showSpectrum && model.domain != "cv" {
                SpectrumView(amplitudes: model.spectrum)
            } else {
                Waveform(points: model.points, cv: model.domain == "cv")
            }
            if model.domain != "cv" {
                Picker("Analysis", selection: $model.showSpectrum) {
                    Text("WAVEFORM").tag(false)
                    Text("SPECTRUM").tag(true)
                }.pickerStyle(.segmented)
            }
            HStack {
                Text(model.domain == "cv" ? (model.live ? "LIVE CV" : "GATE 500 ms / WINDOW 2 s") : "PEAK \(model.peak)  RMS \(model.rms)")
                Spacer()
                Text(model.live ? "21.3 ms / generated" : "0 — 2 s")
            }.font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    var controlPanel: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if model.superMode {
                    Text(model.selected?.engine == "super_plaits" ? "SELECTED LAYERS  →  TEXTURE  →  MORPH  →  SPECTRAL" : "MODAL + PHASE + STRING  →  TEXTURE  →  MORPH  →  SPECTRAL")
                        .font(.system(size: 10, design: .monospaced)).foregroundStyle(accent)
                    Text("Use the bottom pages to edit layers and effects while audio continues. Enable each layer to play it.")
                        .font(.caption).foregroundStyle(.secondary)
                } else if model.rackMode {
                    Button("SAVE ARRANGEMENT") { model.saveArrangement() }
                    ForEach(Array(model.rackRoutes.enumerated()), id: \.offset) { _, route in
                        Text(route).font(.system(size: 10, design: .monospaced))
                            .foregroundStyle(accent)
                    }
                    Picker("Module", selection: $model.rackModule) {
                        ForEach(model.rackModules) { module in
                            Text("\(module.id) / \(module.title)").tag(module.id)
                        }
                    }
                    Text("All processors remain active. Only the displayed controls change.")
                        .font(.caption).foregroundStyle(.secondary)
                } else {
                    HStack {
                        Button("SAVE PRESET") { model.savePreset() }
                        Button("LOAD PRESET") {
                            presetRelease = model.selected?.releaseKey ?? ""
                            presetChoices = model.presetChoices()
                            presetsOpen = true
                        }
                        .sheet(isPresented: $presetsOpen) {
                            VStack(alignment: .leading, spacing: 12) {
                                HStack {
                                    Text("Preset library").font(.headline)
                                    Spacer()
                                    Button("Browse files…") {
                                        presetsOpen = false
                                        model.loadPreset()
                                    }
                                    Button("Back") { presetsOpen = false }
                                }
                                Text("Compatible saved sounds for the selected release.")
                                    .font(.caption).foregroundStyle(.secondary)
                                ScrollView {
                                    LibraryBrowser(choices: presetChoices, choosePreset: { url, snapshot in
                                        presetsOpen = false
                                        model.applyPresetSnapshot(snapshot, title: url.lastPathComponent,
                                                                  releaseKey: presetRelease)
                                    }) { _ in }
                                }
                            }.padding(16).frame(width: 440, height: 480)
                        }
                    }.font(.system(size: 11, weight: .medium, design: .monospaced))
                }
                ForEach(model.visibleControls, id: \.self) { key in
                    if let index = model.controls.firstIndex(where: { $0.id == key }) {
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(model.controls[index].label)
                                Spacer()
                                Text(model.controlDisplay(index)).font(.system(size: 11, design: .monospaced))
                            }
                            if let range = model.controls[index].integerRange {
                                HStack {
                                    Button("−") {
                                        model.controlBinding(index).wrappedValue = range.adjust(model.controls[index].normalized, by: -1)
                                    }
                                    Slider(value: model.controlBinding(index), in: 0...1, step: range.step).tint(accent)
                                    Button("+") {
                                        model.controlBinding(index).wrappedValue = range.adjust(model.controls[index].normalized, by: 1)
                                    }
                                    if range.low == -1 {
                                        Button("INHERIT") { model.controlBinding(index).wrappedValue = 0 }
                                    }
                                }
                            } else if model.cartridgePages.widgets[key] == "knob" {
                                CartridgeKnob(value: model.controlBinding(index),
                                              label: model.controls[index].label, accent: accent)
                            } else {
                                Slider(value: model.controlBinding(index), in: 0...1).tint(accent)
                            }
                        }
                    }
                }
                if !model.cartridgePages.actions.isEmpty {
                    Text("CARTRIDGE ACTIONS").font(.system(size: 11, weight: .semibold, design: .monospaced))
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 95))], spacing: 8) {
                        ForEach(model.cartridgePages.actions) { action in
                            Button(action.title) { model.executeAction(action) }
                                .disabled(model.actionBusy)
                                .frame(minHeight: 36)
                        }
                    }
                }
                if model.domain != "cv" {
                    Stepper("MIDI NOTE  \(model.note)", value: $model.note, in: 36...84)
                }
                Picker("MIDI INPUT", selection: Binding(get: { model.midiSelection }, set: { model.chooseMidi($0) })) {
                    Text("None").tag(UInt32(0))
                    ForEach(model.midiSources) { source in
                        Text(source.name).tag(source.id)
                    }
                }
                Toggle("Computer keyboard", isOn: Binding(
                    get: { model.keyboardEnabled },
                    set: { enabled in
                        model.keyboardEnabled = enabled
                        if !enabled { model.releaseKeyboard() }
                    }
                ))
                Text("A W S E D F T G Y H U J K")
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundStyle(.secondary)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 4), spacing: 8) {
                    ForEach([0, 2, 4, 5, 7, 9, 11, 12], id: \.self) { interval in
                        let key = min(127, model.note + interval)
                        Button { model.togglePad(key) } label: {
                            Text("\(key)").font(.system(.body, design: .monospaced))
                                .frame(maxWidth: .infinity, minHeight: 40)
                                .background(model.held.contains(key) ? accent.opacity(0.5) : Color(white: 0.12))
                        }.buttonStyle(.plain)
                    }
                }
                Text("Pads latch; keyboard and MIDI notes release normally. Live edits are buffered; prepare-only controls reset effect history.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

@main
@MainActor
struct RovePreview {
    static func main() {
        NSLog("ROVE: entering native main")
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        let icon = NSImage(size: NSSize(width: 128, height: 128), flipped: false) { rect in
            NSColor.black.setFill()
            NSBezierPath(roundedRect: rect.insetBy(dx: 4, dy: 4), xRadius: 25, yRadius: 25).fill()
            NSColor.systemCyan.setStroke()
            let wave = NSBezierPath()
            wave.lineWidth = 6
            wave.lineCapStyle = .round
            wave.move(to: NSPoint(x: 18, y: 64))
            for point in [(34, 64), (46, 94), (64, 34), (82, 82), (94, 64), (110, 64)] {
                wave.line(to: NSPoint(x: CGFloat(point.0), y: CGFloat(point.1)))
            }
            wave.stroke()
            return true
        }
        app.applicationIconImage = icon
        let model = PreviewModel()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 960, height: 540),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false)
        window.title = "ROVE OS — Cartridge Lab"
        window.minSize = NSSize(width: 540, height: 480)
        window.isReleasedWhenClosed = false
        let delegate = PreviewApplicationDelegate(window: window)
        app.delegate = delegate
        let menu = NSMenu()
        let item = NSMenuItem()
        let applicationMenu = NSMenu()
        applicationMenu.addItem(withTitle: "Quit ROVE Next",
                                action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        item.submenu = applicationMenu
        menu.addItem(item)
        app.mainMenu = menu
        window.contentViewController = NSHostingController(rootView: Root(model: model)
            .frame(minWidth: 540, minHeight: 480))
        window.center()
        NSLog("ROVE: window constructed; starting application event loop")
        withExtendedLifetime(delegate) { app.run() }
        NSLog("ROVE: application event loop returned")
    }
}

@MainActor
private final class PreviewApplicationDelegate: NSObject, NSApplicationDelegate {
    private let window: NSWindow

    init(window: NSWindow) { self.window = window }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSLog("ROVE: application did finish launching")
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        NSLog("ROVE: window visible=%@ key=%@", String(window.isVisible), String(window.isKeyWindow))
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
