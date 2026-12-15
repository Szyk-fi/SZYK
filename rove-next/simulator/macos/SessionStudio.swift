import AppKit
import AVFoundation
import SwiftUI

@MainActor
final class SessionStudioModel: ObservableObject {
    @Published private(set) var tiles: [Tile]
    @Published private(set) var deploymentBusy = false
    @Published private(set) var deploymentStatus = ""
    @Published var strips: [SessionStrip] = []
    @Published var focus: UInt64?
    @Published var view: SessionViewState?
    @Published var info: SessionViewInfo?
    @Published var master = 1.0
    @Published var system: SessionSystem?
    @Published private(set) var timing: SessionTiming?
    @Published private(set) var device: SessionDevice?
    @Published private(set) var resources: SessionResources?
    @Published private(set) var peripheralRoutes: SessionPeripheralRoutes?
    @Published var visual: SessionVisual?
    @Published var telemetry = ArtTelemetry()
    @Published private(set) var performanceRoutes: [UInt64: Bool] = [:]
    @Published private(set) var rhythm: SessionRhythm?
    @Published private(set) var audioPatches: SessionAudioPatches?
    @Published private(set) var modulations: SessionModulations?
    @Published private(set) var heldNotes: [Int: UInt8] = [:]
    @Published private(set) var midiSources: [MidiSource] = []
    @Published private(set) var midiSource: UInt32 = 0
    @Published var status = "Start a persistent session"
    @Published var peak = 0.0
    @Published var running = false
    @Published var busy = false
    @Published private(set) var autoRecovery = false
    @Published private(set) var recoveryStatus = "Automatic recovery off"
    private let runtime: String
    private let store: String
    private var pipe: SessionPipe?
    private var engine: AVAudioEngine?
    private var player: AVAudioPlayerNode?
    private var timer: Timer?
    private var queued = 0
    private var batchesSinceMeters = 0
    private var batchesSinceVisual = 0
    private var started = false
    private var outstanding = false {
        didSet {
            if outstanding { requestStartedAt = ProcessInfo.processInfo.systemUptime }
        }
    }
    private var requestStartedAt = 0.0
    private var recoveryDirty = false
    private var lastRecovery = 0.0
    private var command: String?
    private var fmLoadCompletion: ((String) -> Void)?
    private var token = UUID()
    private var performance = PerformanceState()
    private var pendingNotes: String?
    private var midi: MidiInput?
    private var lastMidiRefresh = 0.0

    init(runtime: String, store: String, tiles: [Tile]) {
        self.runtime = runtime
        self.store = store
        self.tiles = tiles
    }

    func refreshCatalog() {
        updateCatalog(package: nil)
    }

    func installPackage(_ url: URL) {
        guard url.pathExtension == "roveapp" else {
            deploymentStatus = "Choose a .roveapp cartridge"
            return
        }
        updateCatalog(package: url)
    }

    // Package validation and store IO use a separate process, not the live
    // host pipe. The audio pump remains independent of deploymentBusy.
    private func updateCatalog(package: URL?) {
        guard !deploymentBusy else { return }
        deploymentBusy = true
        deploymentStatus = package == nil ? "Refreshing library…" : "Testing cartridge independently…"
        let executable = runtime
        let destination = store
        Task { @MainActor in
            let result = await Task.detached(priority: .utility) {
                Result { () -> ([Tile], String) in
                    var message = "Library refreshed"
                    if let package {
                        let rows = try PreviewModel.invoke(runtime: executable,
                            args: ["author", "deploy", destination, package.path])
                        guard rows.count == 2, rows[0].count == 6, rows[0][0] == "tested",
                              rows[1].count == 3, rows[1][0] == "installed" else {
                            throw HostError(message: "Unexpected deployment reply; refresh the library to check installation")
                        }
                        message = "Tested and installed " + rows[1][1] + "@" + rows[1][2]
                    }
                    do {
                        let rows = try PreviewModel.invoke(runtime: executable,
                            args: ["preview", "catalog-all", destination])
                        let tiles = try rows.map { row -> Tile in
                            guard row.count == 6, row[0] == "tile" else {
                                throw HostError(message: "Invalid library row")
                            }
                            return Tile(id: row[1], release: row[2], title: row[3], icon: row[4], engine: row[5])
                        }
                        guard Set(tiles.map(\.releaseKey)).count == tiles.count else {
                            throw HostError(message: "Duplicate library release")
                        }
                        return (tiles, message)
                    } catch {
                        throw HostError(message: message + "; catalog refresh failed: " + error.localizedDescription)
                    }
                }
            }.value
            deploymentBusy = false
            do {
                let (next, message) = try result.get()
                tiles = next
                deploymentStatus = message
            } catch {
                deploymentStatus = error.localizedDescription
            }
        }
    }

    func start(restoreRecovery: Bool = false) {
        guard !running else { return }
        do {
            let checkpoints = URL(fileURLWithPath: store).deletingLastPathComponent()
                .appendingPathComponent("host-sessions").path
            let pipe = try SessionPipe(runtime: runtime, store: store, checkpoints: checkpoints)
            self.pipe = pipe
            let engine = AVAudioEngine()
            let player = AVAudioPlayerNode()
            guard let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2) else {
                throw HostError(message: "Cannot create audio format")
            }
            engine.attach(player)
            engine.connect(player, to: engine.mainMixerNode, format: format)
            self.engine = engine
            self.player = player
            try engine.start()
            running = true
            status = "Session running. Launch a cartridge."
            installMidi()
            timer = Timer.scheduledTimer(withTimeInterval: 0.008, repeats: true) { [weak self] _ in
                Task { @MainActor in
                    self?.refreshMidi()
                    self?.pump()
                }
            }
            send(restoreRecovery ? "load-recovery" : "list")
        } catch { stop(); status = error.localizedDescription }
    }

    func send(_ value: String) {
        guard running, !busy else { return }
        command = value
        busy = true
        pump()
    }

    /// One outstanding FM load, completed only after the refreshed host
    /// snapshot has been validated. A stopped pipe has an unknown outcome.
    func sendFmLoad(_ value: String, completion: @escaping (String) -> Void) -> Bool {
        guard running, !busy, fmLoadCompletion == nil else { return false }
        fmLoadCompletion = completion
        send(value)
        return true
    }

    private func finishFmLoad(_ reply: String) {
        let completion = fmLoadCompletion
        fmLoadCompletion = nil
        completion?(reply)
    }

    private func installMidi() {
        do {
            midi = try MidiInput(receive: { [weak self] words in
                guard let self, self.running else { return }
                if words.contains(UInt32.max) {
                    self.performance.clearMidi()
                } else {
                    for word in words { self.performance.accept(word) }
                }
                self.publishNotes()
            }, disconnected: { [weak self] in
                guard let self else { return }
                self.midiSource = 0
                self.performance.clearMidi()
                self.publishNotes()
            })
            lastMidiRefresh = 0
            refreshMidi()
        } catch { status = error.localizedDescription }
    }

    private func refreshMidi() {
        let now = ProcessInfo.processInfo.systemUptime
        guard let midi, now - lastMidiRefresh >= 1 else { return }
        lastMidiRefresh = now
        let sources = midi.sources()
        if midiSources != sources { midiSources = sources }
        midi.checkConnection(sources)
    }

    func chooseMidi(_ source: UInt32) {
        guard running, let midi else { return }
        do {
            try midi.connect(source)
            midiSource = source
        } catch { status = error.localizedDescription }
    }

    func togglePad(_ key: Int, velocity: UInt8 = 110) {
        guard running else { return }
        performance.togglePad(key, velocity: velocity)
        publishNotes()
    }

    func setPad(_ key: Int, velocity: UInt8) {
        guard running, performance.setPad(key, velocity: velocity) else { return }
        publishNotes()
    }

    func releaseNotes() {
        performance.clearAll()
        publishNotes()
    }

    private func publishNotes() {
        let next = performance.notes
        guard next != heldNotes else { return }
        heldNotes = next
        if running {
            pendingNotes = performance.snapshot
            pump()
        }
    }

    func setAutoRecovery(_ enabled: Bool) {
        autoRecovery = enabled
        recoveryDirty = enabled && !strips.isEmpty
        lastRecovery = ProcessInfo.processInfo.systemUptime
        recoveryStatus = enabled ? "Automatic recovery enabled" : "Automatic recovery off"
    }

    private func pump() {
        guard running, let pipe else { return }
        let now = ProcessInfo.processInfo.systemUptime
        if outstanding {
            if now - requestStartedAt >= 5 {
                NSLog("ROVE: persistent host response timed out")
                stop()
                status = "Host response timed out. Audio stopped. Restore the last recovery checkpoint or start a new session."
            }
            return
        }
        let request = token
        if let command {
            self.command = nil
            outstanding = true
            pipe.request([command, "list", "view-detail", "view-info", "master-level", "system", "visual", "performance-routes", "audio-patches", "mod-patches", "rhythm-status"]) { [weak self] result in
                guard let self, self.token == request else { return }
                self.outstanding = false
                self.busy = false
                do {
                    let rows = try result.get()
                    guard rows.count == 11, let list = SessionProtocol.list(rows[1]),
                          let master = SessionProtocol.master(rows[4]),
                          let system = SessionSystem.parse(rows[5]), system.focus == list.0,
                          system.open == list.1.count,
                          system.running == list.1.filter({ $0.running }).count,
                          let routes = SessionProtocol.performanceRoutes(rows[7]),
                          routes.keys.allSatisfy({ id in list.1.contains(where: { $0.id == id && $0.running }) }),
                          let patches = SessionAudioPatches.parse(rows[8]),
                          patches.endpoints.keys.allSatisfy({ id in list.1.contains(where: { $0.id == id }) }),
                          let mods = SessionModulations.parse(rows[9]),
                          (mods.sources + mods.targets + mods.gates).allSatisfy({ p in list.1.contains(where: { $0.id == p.instance }) }),
                          let rhythm = SessionRhythm.parse(rows[10]),
                          rhythm.targets.allSatisfy({ id in list.1.contains(where: { $0.id == id && $0.running }) }) else {
                        throw HostError(message: "Invalid session list")
                    }
                    self.focus = list.0
                    self.strips = list.1
                    self.master = master
                    self.system = system
                    self.performanceRoutes = routes
                    self.audioPatches = patches
                    self.modulations = mods
                    self.rhythm = rhythm
                    self.batchesSinceMeters = 0
                    if list.0 == nil {
                        self.view = nil
                        self.info = nil
                        self.visual = nil
                        self.telemetry = ArtTelemetry()
                    } else {
                        guard let view = SessionViewState.parse(rows[2]), view.instance == list.0,
                              let info = SessionViewInfo.parse(rows[3]), info.instance == view.instance,
                              info.generation == view.generation, system.generation == view.generation,
                              view.width == system.width, view.height == system.height,
                              view.page < info.pages.count,
                              view.bank < info.bankCount,
                              let visual = SessionVisual.parse(rows[6]), visual.instance == view.instance,
                              visual.generation == view.generation else {
                            throw HostError(message: "Invalid session view")
                        }
                        self.view = view
                        self.info = info
                        self.visual = visual
                    }
                    if command == "save-recovery" {
                        self.lastRecovery = ProcessInfo.processInfo.systemUptime
                        if rows[0] == "ok ok" {
                            self.recoveryDirty = false
                            self.recoveryStatus = "Recovery saved at " + Date().formatted(date: .omitted, time: .standard)
                        } else {
                            self.setAutoRecovery(false)
                            self.recoveryStatus = "Recovery failed: " + rows[0]
                        }
                    } else {
                        if rows[0].hasPrefix("ok fm-captured ") {
                            self.status = "Saved voice to FM library • " + String(rows[0].dropFirst(15))
                        } else {
                            self.status = rows[0].hasPrefix("error ") ? rows[0] : "OK • " + command
                        }
                        if !rows[0].hasPrefix("error "), self.autoRecovery,
                           let verb = command.split(separator: " ").first,
                           ["launch", "show", "home", "close", "suspend", "resume", "set",
                            "action", "strip", "master", "encoder", "fm-algorithm", "fm-load", "ui-action", "load-session",
                            "recover", "audio-connect", "audio-disconnect", "mod-connect", "mod-disconnect", "monitor",
                            "rhythm-bind", "rhythm-load", "rhythm-clear", "rhythm-tempo", "rhythm-context",
                            "rhythm-lane", "rhythm-swing", "rhythm-texture"].contains(String(verb)) {
                            self.recoveryDirty = true
                        }
                    }
                    if command.hasPrefix("fm-load ") {
                        self.finishFmLoad(rows[0])
                    }
                    self.pump()
                } catch { self.stop(); self.status = error.localizedDescription }
            }
            return
        }
        // Keep only the newest complete snapshot while an operator request is
        // outstanding; never drop the final release just because the UI is busy.
        // Refill audio first when the queue is low.
        if queued >= 2, let notes = pendingNotes {
            pendingNotes = nil
            outstanding = true
            pipe.request(["performance-notes " + notes, "performance-routes"]) { [weak self] result in
                guard let self, self.token == request else { return }
                self.outstanding = false
                do {
                    let rows = try result.get()
                    guard rows.count == 2, rows[0] == "ok ok",
                          let routes = SessionProtocol.performanceRoutes(rows[1]) else {
                        throw HostError(message: "Performance input rejected; audio stopped")
                    }
                    self.performanceRoutes = routes
                    self.pump()
                } catch { self.stop(); self.status = error.localizedDescription }
            }
            return
        }
        // Coalesce settings changes; never write a checkpoint from an audio callback.
        if queued >= 2 && autoRecovery && recoveryDirty && now - lastRecovery >= 5 {
            send("save-recovery")
            return
        }
        // Analyze at most once per three rendered buffers, only for artwork.
        if queued >= 2 && batchesSinceVisual >= 3 && visual?.shapes.isEmpty == false {
            outstanding = true
            batchesSinceVisual = 0
            pipe.request(["telemetry"]) { [weak self] result in
                guard let self, self.token == request else { return }
                self.outstanding = false
                do {
                    let rows = try result.get()
                    guard rows.count == 1, let telemetry = SessionProtocol.telemetry(rows[0]) else {
                        throw HostError(message: "Invalid visual telemetry")
                    }
                    self.telemetry = telemetry
                    self.pump()
                } catch { self.stop(); self.status = error.localizedDescription }
            }
            return
        }
        // Poll only after buffering audio, never on a render callback.
        if queued >= 2 && batchesSinceMeters >= 12 {
            outstanding = true
            batchesSinceMeters = 0
            pipe.request(["list", "rhythm-status", "audio-timing", "device status", "resource-detail", "device routes"]) { [weak self] result in
                guard let self, self.token == request else { return }
                self.outstanding = false
                do {
                    let rows = try result.get()
                    guard rows.count == 6, let routes = SessionPeripheralRoutes.parse(rows[5]),
                          let resources = SessionResources.parse(rows[4]),
                          let timing = SessionTiming.parse(rows[2]),
                          let device = SessionDevice.parse(rows[3]),
                          let list = SessionProtocol.list(rows[0]),
                          list.0 == self.focus, let rhythm = SessionRhythm.parse(rows[1]),
                          rhythm.targets.allSatisfy({ id in list.1.contains(where: { $0.id == id && $0.running }) }) else { throw HostError(message: "Invalid meter snapshot") }
                    self.strips = list.1
                    self.rhythm = rhythm
                    self.timing = timing
                    self.device = device
                    self.resources = resources
                    self.peripheralRoutes = routes
                    self.pump()
                } catch { self.stop(); self.status = error.localizedDescription }
            }
            return
        }
        guard queued < 3 else { return }
        outstanding = true
        pipe.request(Array(repeating: "render-pcm", count: 8)) { [weak self] result in
            guard let self, self.token == request else { return }
            self.outstanding = false
            do {
                try self.schedule(result.get(), token: request)
                self.pump()
            } catch { self.stop(); self.status = error.localizedDescription }
        }
    }

    private func schedule(_ lines: [String], token: UUID) throws {
        guard let player, lines.count == 8,
              let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2),
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 1024),
              let channels = buffer.floatChannelData else { throw HostError(message: "Invalid PCM batch") }
        var peak = 0.0
        for (block, line) in lines.enumerated() {
            guard let samples = SessionProtocol.pcm(line) else { throw HostError(message: "Invalid PCM") }
            for i in 0..<128 {
                let left = samples[i * 2], right = samples[i * 2 + 1]
                channels[0][block * 128 + i] = left
                channels[1][block * 128 + i] = right
                peak = max(peak, Double(max(abs(left), abs(right))))
            }
        }
        buffer.frameLength = 1024
        queued += 1
        batchesSinceMeters += 1
        batchesSinceVisual = min(3, batchesSinceVisual + 1)
        player.scheduleBuffer(buffer, completionCallbackType: .dataPlayedBack) { [weak self] _ in
            Task { @MainActor in
                guard let self, self.token == token else { return }
                self.queued = max(0, self.queued - 1)
                self.pump()
            }
        }
        if !started && queued >= 2 { player.play(); started = true }
        self.peak = peak
    }

    func stop() {
        token = UUID()
        running = false
        midi?.close()
        midi = nil
        midiSource = 0
        midiSources = []
        performance.clearAll()
        heldNotes = [:]
        pendingNotes = nil
        performanceRoutes = [:]
        rhythm = nil
        audioPatches = nil
        modulations = nil
        setAutoRecovery(false)
        timer?.invalidate()
        timer = nil
        player?.stop()
        engine?.stop()
        pipe?.stop()
        pipe = nil
        player = nil
        engine = nil
        command = nil
        outstanding = false
        queued = 0
        batchesSinceMeters = 0
        batchesSinceVisual = 0
        started = false
        busy = false
        running = false
        strips = []
        focus = nil
        view = nil
        info = nil
        master = 1.0
        system = nil
        timing = nil
        device = nil
        resources = nil
        peripheralRoutes = nil
        visual = nil
        telemetry = ArtTelemetry()
        peak = 0
        finishFmLoad("")
    }
}

struct SessionStudio: View {
    private enum Surface: String, CaseIterable {
        case home = "HOME", apps = "APPS", controls = "CONTROLS", performance = "PLAY", rhythm = "RHYTHM", patch = "PATCH", mixer = "MIXER", session = "SESSION"
    }

    @StateObject private var model: SessionStudioModel
    private let runtime: String
    private let store: String
    @State private var samplerOpen = false
    @State private var fmLibraryOpen = false
    @State private var fmCaptureName = ""
    @Environment(\.dismiss) private var dismiss
    @State private var surface = Surface.home
    @State private var padVelocity = 110.0
    @State private var latchedPads = true
    @State private var patchFrom = UInt64.max
    @State private var patchTo = UInt64.max
    @State private var modFrom: ModPort?
    @State private var modTo: ModPort?
    @State private var modDepth = 1.0
    @State private var search = ""
    @State private var checkpoint = "session"
    @State private var handDistance = 250.0
    @State private var handTarget: ModPort?
    @State private var handDepth = 0.5
    @State private var expansionSlot = 0
    @State private var expansionGate: ModPort?
    @State private var confirmRestart = false
    @State private var restoreOnRestart = false

    init(runtime: String, store: String, tiles: [Tile]) {
        self.runtime = runtime
        self.store = store
        _model = StateObject(wrappedValue: SessionStudioModel(runtime: runtime, store: store, tiles: tiles))
    }

    private var columns: [GridItem] {
        Array(repeating: GridItem(.flexible(), spacing: 8), count: model.system?.width == 1080 ? 2 : 4)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("ROVE / LIVE SESSION").font(.system(.title2, design: .monospaced))
                Spacer()
                Text(String(format: "PEAK %.3f", model.peak)).monospacedDigit()
                Button("EXIT LAB") { model.stop(); dismiss() }.disabled(model.deploymentBusy)
            }
            if let system = model.system {
                HStack {
                    Text("RUN \(system.running) / OPEN \(system.open) / \(system.instanceLimit)")
                    Spacer()
                    Text("DSP OPS \(system.programUsage)/\(system.programLimit)")
                    if let timing = model.timing {
                        Text("HOST P99 \(Double(timing.p99) / 1_000_000, specifier: "%.2f") ms / MISS \(timing.misses)")
                            .foregroundStyle(timing.misses > 0 ? Color.orange : Color.secondary)
                    }
                    Text("\(system.width) × \(system.height)")
                }.font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    switch surface {
                    case .home: catalog
                    case .apps: switcher
                    case .controls: focusedControls
                    case .performance: performancePanel
                    case .rhythm: RhythmStudio(status: model.rhythm, strips: model.strips,
                        title: { title($0) }, send: { model.send($0) }, enabled: model.running && !model.busy)
                    case .patch: patchPanel
                    case .mixer: mixer
                    case .session: sessionSettings
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Text(model.status).font(.caption).foregroundStyle(.secondary)
            if surface == .controls, let view = model.view, let info = model.info {
                pageStrip(view, info)
                    .disabled(!model.running || model.busy)
            }
            Divider()
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(Surface.allCases, id: \.self) { item in
                        Button {
                            if item == .home && model.running { model.send("home") }
                            surface = item
                        } label: {
                            Text(item.rawValue)
                                .font(.system(.headline, design: .monospaced))
                                .padding(.horizontal, 18).frame(minHeight: 44)
                                .background(surface == item ? Color.cyan.opacity(0.25) : Color(white: 0.1))
                        }.buttonStyle(.plain)
                    }
                }
            }.disabled(model.busy)
        }.padding(20).frame(minWidth: 540, minHeight: 520)
            .background(Color.black).preferredColorScheme(.dark)
            .onAppear { model.start(); model.refreshCatalog() }
            .onDisappear { model.stop() }
            .interactiveDismissDisabled(model.deploymentBusy)
            .sheet(isPresented: $samplerOpen, onDismiss: { model.refreshCatalog() }) {
                SamplerStudio(runtime: runtime, store: store)
            }
            .sheet(isPresented: $fmLibraryOpen, onDismiss: { model.refreshCatalog() }) {
                FmLibraryStudio(runtime: runtime, store: store, loadIntoSuspended: fmLoadAction)
            }
            .confirmationDialog(restoreOnRestart ? "Restore saved recovery and discard unsaved session?" :
                                "Restart and discard unsaved live session?", isPresented: $confirmRestart) {
                Button(restoreOnRestart ? "Restore" : "Restart", role: .destructive) {
                    model.stop()
                    model.start(restoreRecovery: restoreOnRestart)
                }
                Button("Cancel", role: .cancel) {}
            }
    }

    private var catalog: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("INSTALLED CARTRIDGES").font(.headline)
            HStack {
                Button("TEST & INSTALL") {
                    let panel = NSOpenPanel()
                    panel.canChooseDirectories = false
                    panel.allowsMultipleSelection = false
                    panel.message = "Test and install into this session's cartridge store"
                    panel.begin { response in
                        if response == .OK, let url = panel.url {
                            Task { @MainActor in model.installPackage(url) }
                        }
                    }
                }
                Button("REFRESH LIBRARY") { model.refreshCatalog() }
                Button("SAMPLER STUDIO") { samplerOpen = true }
                Button("FM LIBRARY") { fmLibraryOpen = true }
                if model.deploymentBusy { ProgressView().controlSize(.small) }
            }.disabled(model.deploymentBusy)
            if !model.deploymentStatus.isEmpty {
                Text(model.deploymentStatus).font(.caption).foregroundStyle(.secondary)
            }
            TextField("Search cartridges", text: $search)
            LazyVGrid(columns: columns, spacing: 8) {
                ForEach(model.tiles.filter { search.isEmpty || $0.title.localizedCaseInsensitiveContains(search)
                    || $0.id.localizedCaseInsensitiveContains(search) }, id: \.releaseKey) { tile in
                    Button {
                        model.send("launch \(tile.id) \(tile.release)")
                        surface = .controls
                    } label: {
                        VStack(alignment: .leading, spacing: 8) {
                            Image(systemName: tile.symbol).font(.system(size: 28)).foregroundStyle(.cyan)
                            Text(tile.title).font(.headline)
                            Text("v\(tile.release)").font(.caption).foregroundStyle(.secondary)
                        }
                        .frame(maxWidth: .infinity, minHeight: 96, alignment: .leading)
                        .padding(10).background(Color(white: 0.09))
                    }.buttonStyle(.plain)
                }
            }.disabled(!model.running || model.busy || (model.system.map { $0.open >= $0.instanceLimit } ?? false))
        }
    }

    private var switcher: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("OPEN APPLICATIONS").font(.headline)
            if model.strips.isEmpty { Text("No open applications").foregroundStyle(.secondary) }
            ForEach(model.strips) { strip in
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(title(strip)).font(.headline)
                        Spacer()
                        Text(strip.running ? "RUNNING" : "SUSPENDED").font(.caption)
                    }
                    HStack {
                        Button("OPEN") {
                            model.send("show \(strip.id)")
                            surface = .controls
                        }
                        Button(strip.running ? "SUSPEND" : "RESUME") {
                            model.send("\(strip.running ? "suspend" : "resume") \(strip.id)")
                        }
                        Button("CLOSE") { model.send("close \(strip.id)") }
                    }
                }.padding(10).background(model.focus == strip.id ? Color.cyan.opacity(0.15) : Color(white: 0.09))
            }
        }.disabled(!model.running || model.busy)
    }

    private var fmLoadAction: ((FmLibraryVoice, @escaping (FmLoadReply) -> Void) -> Bool)? {
        guard surface == .controls, let target = model.view, target.fm != nil,
              model.strips.contains(where: { $0.id == target.instance && !$0.running }) else { return nil }
        return { voice, completion in
            guard model.running, !model.busy, let current = model.view,
                  current.instance == target.instance, current.generation == target.generation,
                  model.strips.contains(where: { $0.id == target.instance && !$0.running }) else { return false }
            let command: String
            if let bank = voice.bank, let checksum = voice.checksum {
                command = "fm-load \(target.generation) library \(bank) \(checksum) \(voice.index)"
            } else {
                command = "fm-load \(target.generation) factory \(voice.index)"
            }
            return model.sendFmLoad(command) { reply in
                completion(FmLoadReply.parse(reply, instance: target.instance))
            }
        }
    }

    @ViewBuilder private var focusedControls: some View {
        if let view = model.view, let info = model.info,
           let strip = model.strips.first(where: { $0.id == view.instance }) {
            VStack(alignment: .leading, spacing: 12) {
                Text(title(strip)).font(.title2)
                Text(strip.running ? "RUNNING" : "SUSPENDED").font(.caption)
                if let visual = model.visual, !visual.shapes.isEmpty {
                    ArtworkCanvas(shapes: visual.shapes, values: visual.values, telemetry: model.telemetry)
                        .frame(height: 220)
                    Text("CARTRIDGE ART / MASTER MIX TELEMETRY").font(.caption2).foregroundStyle(.secondary)
                }
                if let fm = view.fm {
                    HStack {
                        Button("FM PATCH LIBRARY") { fmLibraryOpen = true }
                        TextField("Patch ID (max 10)", text: $fmCaptureName)
                            .textFieldStyle(.roundedBorder)
                        Button("SAVE VOICE") {
                            model.send("fm-capture \(view.generation) \(fmCaptureName)")
                        }
                        .disabled(!SampleBankDraft.validID(fmCaptureName) || fmCaptureName.utf8.count > 10)
                    }
                    Text(strip.running
                         ? "Save a voice without replacing any bank. Suspend the instrument to load a different voice."
                         : "Load a library voice into this suspended instrument, then resume to play.")
                        .font(.caption2).foregroundStyle(.secondary)
                    FmRoutingPanel(routing: fm, accent: CartridgePalette.accent(model.visual?.theme),
                                   selectAlgorithm: { raw in
                        model.send("fm-algorithm \(view.generation) \(raw)")
                    }, selectOperator: { index in
                        if let page = info.pages.firstIndex(of: "op\(6 - index)") {
                            model.send("page \(view.generation) \(page)")
                        }
                    })
                }
                if let envelope = view.envelope {
                    FmEnvelopePanel(envelope: envelope, accent: CartridgePalette.accent(model.visual?.theme),
                                    editable: { slot in
                        view.controls.contains(where: { $0.0 == envelope.key(slot) })
                    }, change: { slot, raw in
                        if (-1...99).contains(raw),
                           let index = view.controls.firstIndex(where: { $0.0 == envelope.key(slot) }) {
                            model.send("encoder \(view.generation) \(index) \(Double(raw + 1) / 100)")
                        }
                    }).id("\(view.instance):\(view.generation)")
                }
                if let enabled = model.performanceRoutes[strip.id] {
                    HStack {
                        Button(enabled ? "UNROUTE PLAY" : "ROUTE PLAY") {
                            model.send("performance-target \(strip.id) \(enabled ? 0 : 1)")
                        }
                        Button("PLAY") { surface = .performance }
                    }
                }
                LazyVGrid(columns: columns, spacing: 8) {
                    ForEach(Array(view.controls.enumerated()), id: \.offset) { index, control in
                        let range = view.integerRanges[control.0]
                        let previous = range?.adjust(control.1, by: -1) ?? max(0, control.1 - 0.05)
                        let next = range?.adjust(control.1, by: 1) ?? min(1, control.1 + 0.05)
                        VStack(alignment: .leading, spacing: 8) {
                            Text("E\(index + 1) / \(control.0)").font(.system(.caption, design: .monospaced))
                            Text(range?.display(control.1) ?? control.1.formatted(.number.precision(.fractionLength(3))))
                                .monospacedDigit()
                            ProgressView(value: control.1).tint(CartridgePalette.accent(model.visual?.theme))
                            HStack {
                                Button("−") { model.send("encoder \(view.generation) \(index) \(previous)") }
                                    .disabled(previous == control.1)
                                Button("+") { model.send("encoder \(view.generation) \(index) \(next)") }
                                    .disabled(next == control.1)
                                if range?.low == -1 {
                                    Button("INHERIT") { model.send("encoder \(view.generation) \(index) 0") }
                                        .disabled(control.1 == 0)
                                }
                            }
                        }.frame(maxWidth: .infinity, alignment: .leading)
                            .padding(10).background(Color(white: 0.09))
                    }
                }
                if !info.actions.isEmpty {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 100))]) {
                        ForEach(info.actions, id: \.self) { action in
                            Button(action.uppercased()) { model.send("ui-action \(view.generation) \(action)") }
                        }
                    }
                }
            }.disabled(!model.running || model.busy)
        } else {
            Text("Choose an installed cartridge or open application.").foregroundStyle(.secondary)
        }
    }

    private var performancePanel: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("PERFORMANCE BUS").font(.headline)
                Spacer()
                Button("RELEASE ALL") { model.releaseNotes() }
                    .disabled(!model.running)
            }
            Picker("MIDI input", selection: Binding(get: { model.midiSource },
                                                    set: { model.chooseMidi($0) })) {
                Text("None").tag(UInt32(0))
                ForEach(model.midiSources) { source in
                    Text(source.name).tag(source.id)
                }
            }.disabled(!model.running)
            Text("Route pads and MIDI to one or more running instruments. Routes stay active when switching screens.")
                .font(.caption).foregroundStyle(.secondary)
            ForEach(model.strips.filter { model.performanceRoutes[$0.id] != nil }) { strip in
                let enabled = model.performanceRoutes[strip.id] == true
                Button {
                    model.send("performance-target \(strip.id) \(enabled ? 0 : 1)")
                } label: {
                    HStack {
                        Text(title(strip))
                        Spacer()
                        Text(enabled ? "ROUTED" : "OFF").foregroundStyle(enabled ? Color.cyan : Color.secondary)
                    }.padding(10).background(Color(white: 0.09))
                }.buttonStyle(.plain).disabled(!model.running || model.busy)
            }
            HStack {
                Toggle("LATCH", isOn: $latchedPads)
                    .onChange(of: latchedPads) { _ in
                        for key in 60..<76 { model.setPad(key, velocity: 0) }
                    }
                Text("VELOCITY \(Int(padVelocity))").monospacedDigit()
                Slider(value: $padVelocity, in: 1...127, step: 1)
            }.disabled(!model.running)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 4), spacing: 8) {
                ForEach(60..<76, id: \.self) { key in
                    if latchedPads {
                        Button { model.togglePad(key, velocity: UInt8(padVelocity)) } label: {
                        Text("\(key)").font(.system(.headline, design: .monospaced))
                            .frame(maxWidth: .infinity, minHeight: 64)
                            .background(model.heldNotes[key] != nil ? Color.cyan.opacity(0.35) : Color(white: 0.12))
                        }.buttonStyle(.plain)
                    } else {
                        Text("\(key)").font(.system(.headline, design: .monospaced))
                            .frame(maxWidth: .infinity, minHeight: 64)
                            .background(model.heldNotes[key] != nil ? Color.cyan.opacity(0.35) : Color(white: 0.12))
                            .gesture(DragGesture(minimumDistance: 0)
                                .onChanged { _ in model.setPad(key, velocity: UInt8(padVelocity)) }
                                .onEnded { _ in model.setPad(key, velocity: 0) })
                            .onDisappear { model.setPad(key, velocity: 0) }
                    }
                }
            }.disabled(!model.running)
            Text("Latch mode holds pads until tapped again; momentary mode releases on pointer up. MIDI disconnect clears only MIDI notes. Suspend, restart or engine rebuild requires re-routing.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func pageStrip(_ view: SessionViewState, _ info: SessionViewInfo) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text("PAGE \(view.page + 1)/\(info.pages.count)   BANK \(view.bank + 1)/\(info.bankCount)")
                    .font(.system(.caption, design: .monospaced))
                Spacer()
                Button("PREV BANK") { model.send("bank \(view.generation) \(view.bank - 1)") }.disabled(view.bank == 0)
                Button("NEXT BANK") { model.send("bank \(view.generation) \(view.bank + 1)") }.disabled(view.bank + 1 >= info.bankCount)
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(Array(info.pages.enumerated()), id: \.offset) { index, id in
                        Button {
                            model.send("page \(view.generation) \(index)")
                        } label: {
                            Text(id.uppercased()).padding(.horizontal, 16).frame(minHeight: 40)
                                .background(index == view.page ? Color.cyan.opacity(0.25) : Color(white: 0.1))
                        }.buttonStyle(.plain).disabled(index == view.page)
                    }
                }
            }
        }
    }

    private var patchPanel: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("STEREO PATCH BAY").font(.headline)
            if let patch = model.audioPatches {
                let sources = model.strips.filter { patch.endpoints[$0.id] != nil }
                let targets = model.strips.filter { patch.endpoints[$0.id] == true && $0.id != patchFrom }
                Picker("From", selection: $patchFrom) {
                    Text("Select source").tag(UInt64.max)
                    ForEach(sources) { strip in Text(title(strip)).tag(strip.id) }
                }
                Picker("To", selection: $patchTo) {
                    Text("Select effect input").tag(UInt64.max)
                    ForEach(targets) { strip in Text(title(strip)).tag(strip.id) }
                }
                Button("CONNECT") { model.send("audio-connect \(patchFrom) \(patchTo)") }
                    .disabled(!sources.contains(where: { $0.id == patchFrom })
                              || !targets.contains(where: { $0.id == patchTo })
                              || patch.patches.contains(SessionAudioPatch(from: patchFrom, to: patchTo))
                              || patch.patches.count >= 64)
                Text("\(patch.patches.count) / 64 CONNECTIONS").font(.caption.monospaced())
                if patch.patches.isEmpty {
                    Text("No connections. All audio currently feeds the direct mixer.").foregroundStyle(.secondary)
                }
                ForEach(patch.patches, id: \.self) { edge in
                    HStack {
                        Text(endpointTitle(edge.from))
                        Image(systemName: "arrow.right").foregroundStyle(.cyan)
                        Text(endpointTitle(edge.to))
                        Spacer()
                        Button("DISCONNECT") { model.send("audio-disconnect \(edge.from) \(edge.to)") }
                    }.padding(10).background(Color(white: 0.09))
                }
            }
            modulationPanel
            Text("Connections are unity-gain pre-fader stereo sends. Set the source's mixer level to zero for wet-only routing. Suspended sources send silence. Feedback cycles are rejected.")
                .font(.caption).foregroundStyle(.secondary)
        }.disabled(!model.running || model.busy)
    }

    @ViewBuilder private var modulationPanel: some View {
        if let mods = model.modulations {
            Divider()
            Text("CV / MODULATION").font(.headline)
            Picker("CV source", selection: $modFrom) {
                Text("Select CV output").tag(nil as ModPort?)
                ForEach(mods.sources, id: \.self) { p in
                    Text(endpointTitle(p.instance) + " / " + p.name).tag(Optional(p))
                }
            }
            Picker("Parameter", selection: $modTo) {
                Text("Select live control").tag(nil as ModPort?)
                ForEach(mods.targets, id: \.self) { p in
                    Text(endpointTitle(p.instance) + " / " + p.name).tag(Optional(p))
                }
            }
            HStack {
                Slider(value: $modDepth, in: -1...1)
                Text(modDepth, format: .number.precision(.fractionLength(2))).monospacedDigit()
                Button("CONNECT CV") {
                    if let from = modFrom, let to = modTo {
                        model.send("mod-connect \(from.command) \(to.command) \(modDepth)")
                    }
                }.disabled(!mods.sources.contains(where: { Optional($0) == modFrom })
                            || !mods.targets.contains(where: { Optional($0) == modTo })
                            || mods.routes.contains(where: { Optional($0.to) == modTo })
                            || mods.routes.count >= 32)
            }
            ForEach(mods.routes, id: \.self) { route in
                HStack {
                    Text(endpointTitle(route.from.instance) + " / " + route.from.name)
                    Image(systemName: "arrow.right").foregroundStyle(.cyan)
                    Text(endpointTitle(route.to.instance) + " / " + route.to.name)
                    Text(route.depth, format: .number.precision(.fractionLength(2)))
                    Spacer()
                    Button("REMOVE") { model.send("mod-disconnect \(route.to.command)") }
                }.padding(8).background(Color(white: 0.09))
            }
            ForEach(mods.gates, id: \.self) { p in
                HStack {
                    Text(endpointTitle(p.instance) + " / " + p.name)
                    Spacer()
                    Button("GATE ON") { model.send("signal \(p.command) 1") }
                    Button("GATE OFF") { model.send("signal \(p.command) 0") }
                }
            }
            Text("Preview block-rate CV. Base parameters stay unchanged. Gate controls latch until released.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func endpointTitle(_ id: UInt64) -> String {
        model.strips.first(where: { $0.id == id }).map { title($0) } ?? "#\(id)"
    }

    private var mixer: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(String(format: "MASTER %.2f", model.master)).monospacedDigit()
                Button("−") { model.send("master \(max(0, model.master - 0.05))") }
                Button("+") { model.send("master \(min(1.5, model.master + 0.05))") }
            }
            ForEach(model.strips.filter { model.audioPatches?.endpoints[$0.id] != nil }) { strip in
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(title(strip)).font(.headline)
                        Spacer()
                        Text(String(format: "PK %.3f", strip.peak)).monospacedDigit()
                    }
                    ProgressView(value: min(1, strip.peak)).tint(.cyan)
                    HStack {
                        Text(String(format: "LEVEL %.2f", strip.level)).monospacedDigit()
                        Button("−") { setStrip(strip, level: max(0, strip.level - 0.1)) }
                        Button("+") { setStrip(strip, level: min(1.5, strip.level + 0.1)) }
                        Button(strip.mute ? "UNMUTE" : "MUTE") { setStrip(strip, mute: !strip.mute) }
                        Button(strip.solo ? "UNSOLO" : "SOLO") { setStrip(strip, solo: !strip.solo) }
                    }
                    monitorControls(strip)
                }.padding(10).background(Color(white: 0.09))
            }
            Text("Monitoring changes only the master mix. Effects keep processing and patch sends remain wet.").font(.caption).foregroundStyle(.secondary)
        }.disabled(!model.running || model.busy)
    }

    @ViewBuilder private func monitorControls(_ strip: SessionStrip) -> some View {
        if let patch = model.audioPatches, let input = patch.endpoints[strip.id] {
            let monitor = patch.monitors[strip.id] ?? SessionMonitor(direct: true, hear: "processed")
            HStack {
                Button(monitor.direct ? "DIRECT" : "FX ONLY") {
                    model.send("monitor \(strip.id) \(monitor.direct ? 0 : 1) \(monitor.hear)")
                }
                if input {
                    Button("HEAR " + monitor.hear.uppercased()) {
                        let next = monitor.hear == "processed" ? "dry" : monitor.hear == "dry" ? "both" : "processed"
                        model.send("monitor \(strip.id) \(monitor.direct ? 1 : 0) \(next)")
                    }
                }
            }
        }
    }

    private var sessionSettings: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Button("LANDSCAPE") { model.send("orientation landscape") }
                Button("PORTRAIT") { model.send("orientation portrait") }
                Button("REFRESH") { model.send("list") }
            }.disabled(!model.running || model.busy)
            virtualHardwarePanel
            TextField("Checkpoint name", text: $checkpoint)
            HStack {
                Button("SAVE SESSION") { model.send("save-session " + checkpoint) }
                Button("LOAD SESSION") { model.send("load-session " + checkpoint) }
                Button("RESTART HOST") { restoreOnRestart = false; confirmRestart = true }
            }.disabled(!model.running || model.busy)
            Toggle("Automatic recovery", isOn: Binding(get: { model.autoRecovery },
                                                        set: { model.setAutoRecovery($0) }))
                .disabled(!model.running)
            HStack {
                Button("SAVE RECOVERY") { model.send("save-recovery") }
                    .disabled(!model.running || model.busy)
                Button("RESTORE RECOVERY") {
                    if model.running {
                        restoreOnRestart = true
                        confirmRestart = true
                    } else {
                        model.start(restoreRecovery: true)
                    }
                }.disabled(model.busy)
                if !model.running { Button("START") { model.start() } }
            }
            Text(model.recoveryStatus).font(.caption).foregroundStyle(.secondary)
            Text("Restart before restoring named sessions. Live notes and tails are not saved.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var virtualHardwarePanel: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("VIRTUAL HARDWARE").font(.headline)
            if let resources = model.resources {
                Text("ACCOUNTED RAM / \(resources.ram) of \(resources.ramLimit) bytes")
                    .font(.caption).monospacedDigit()
                Text("VIRTUAL SURFACES / \(resources.gpu) of \(resources.gpuLimit) bytes")
                    .font(.caption).monospacedDigit()
                Text("Logical reservations and CPU-backed virtual surfaces; not measured process or native GPU usage.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            HStack {
                Button("ALLOCATE 1080p × 3") { model.send("device gpu-allocate 1 1920 1080 3") }
                Button("CLEAR") { model.send("device gpu-clear 1 0") }
                Button("RELEASE") { model.send("device gpu-release 1") }
            }
            Text("Virtual graphics test surface; duplicate handles and over-budget requests are rejected.")
                .font(.caption).foregroundStyle(.secondary)
            if let device = model.device {
                Text(device.hand.map { "HAND / \($0) mm" } ?? "HAND / NO TARGET")
                    .monospacedDigit()
                HStack {
                    Slider(value: $handDistance, in: 1...2000, step: 1)
                    Text("\(Int(handDistance)) mm").monospacedDigit()
                    Button("APPLY") { model.send("device hand \(Int(handDistance))") }
                    Button("LOSE TARGET") { model.send("device hand -") }
                }
                ForEach(device.slots.indices, id: \.self) { slot in
                    HStack {
                        Text("SLOT \(slot + 1)")
                        Spacer()
                        if let id = device.slots[slot] {
                            Text("CARD \(id)")
                            Button("REMOVE") { model.send("device detach \(slot)") }
                        } else {
                            Text("EMPTY")
                            Button("INSERT TEST CARD") { model.send("device attach \(slot) \(slot + 1)") }
                        }
                    }
                }
            } else {
                Text("Waiting for device status").foregroundStyle(.secondary)
            }
            peripheralRoutePanel
            Text("Synthetic peripheral state; hand and slot signal routing use the trusted host protocol, not an electrical bus.")
                .font(.caption).foregroundStyle(.secondary)
        }.disabled(!model.running || model.busy)
    }

    @ViewBuilder
    private var peripheralRoutePanel: some View {
        if let mods = model.modulations, let routes = model.peripheralRoutes, let device = model.device {
            Divider()
            Text("HAND MODULATION").font(.headline)
            Picker("Destination", selection: $handTarget) {
                Text("Select live control").tag(nil as ModPort?)
                ForEach(mods.targets, id: \.self) { port in
                    Text(endpointTitle(port.instance) + " / " + port.name).tag(Optional(port))
                }
            }
            HStack {
                Slider(value: $handDepth, in: -1...1)
                Text(handDepth, format: .number.precision(.fractionLength(2))).monospacedDigit()
                Button("CONNECT") {
                    if let target = handTarget {
                        model.send("device hand-connect \(target.command) \(handDepth)")
                    }
                }.disabled(!mods.targets.contains(where: { Optional($0) == handTarget })
                            || routes.hand.contains(where: { Optional($0.target) == handTarget })
                            || mods.routes.contains(where: { Optional($0.to) == handTarget })
                            || routes.hand.count + mods.routes.count >= 32)
            }
            ForEach(routes.hand, id: \.self) { route in
                HStack {
                    Text(endpointTitle(route.target.instance) + " / " + route.target.name)
                    Text(route.depth, format: .number.precision(.fractionLength(2)))
                    Spacer()
                    Button("REMOVE") { model.send("device hand-disconnect \(route.target.command)") }
                }
            }
            Divider()
            Text("EXPANSION SIGNAL TEST").font(.headline)
            Picker("Slot", selection: $expansionSlot) {
                ForEach(device.slots.indices, id: \.self) { slot in
                    Text("Slot \(slot + 1)" + (device.slots[slot] == nil ? " / empty" : " / connected")).tag(slot)
                }
            }
            Picker("Gate input", selection: $expansionGate) {
                Text("Select gate").tag(nil as ModPort?)
                ForEach(mods.gates, id: \.self) { port in
                    Text(endpointTitle(port.instance) + " / " + port.name).tag(Optional(port))
                }
            }
            HStack {
                Button("GATE ON") { expansionSignal(1, device: device) }
                Button("GATE OFF") { expansionSignal(0, device: device) }
            }.disabled(!device.slots.indices.contains(expansionSlot)
                        || device.slots[expansionSlot] == nil
                        || !mods.gates.contains(where: { Optional($0) == expansionGate })
                        || routes.slots.contains(where: { Optional($0.target) == expansionGate && $0.slot != expansionSlot }))
            ForEach(routes.slots, id: \.self) { route in
                HStack {
                    Text("Slot \(route.slot + 1) → " + endpointTitle(route.target.instance) + " / " + route.target.name)
                    Spacer()
                    Button("DISCONNECT") {
                        if device.slots.indices.contains(route.slot), let id = device.slots[route.slot] {
                            model.send("device slot-disconnect \(route.slot) \(id) \(route.target.command)")
                        }
                    }
                }
            }
        }
    }

    private func expansionSignal(_ value: Int, device: SessionDevice) {
        guard device.slots.indices.contains(expansionSlot), let id = device.slots[expansionSlot],
              let target = expansionGate else { return }
        model.send("device slot-signal \(expansionSlot) \(id) \(target.command) \(value)")
    }

    private func title(_ strip: SessionStrip) -> String {
        let name = model.tiles.first(where: { $0.id == strip.package && $0.release == strip.release })?.title ?? strip.package
        return "\(name) / v\(strip.release) / #\(strip.id)"
    }

    private func setStrip(_ strip: SessionStrip, level: Double? = nil, mute: Bool? = nil, solo: Bool? = nil) {
        model.send("strip \(strip.id) \(level ?? strip.level) \((mute ?? strip.mute) ? 1 : 0) \((solo ?? strip.solo) ? 1 : 0)")
    }
}
