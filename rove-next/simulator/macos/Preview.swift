import AppKit
import AVFoundation
import SwiftUI

struct Tile: Identifiable {
    let id: String
    let release: String
    let title: String
    let icon: String
    let engine: String

    var symbol: String {
        switch icon {
        case "Synth": return "waveform"
        case "Envelope": return "waveform.path"
        case "Delay": return "repeat"
        default: return "water.waves"
        }
    }
}

struct Control: Identifiable {
    let id: String
    let label: String
    let unit: String
    var normalized: Double
    let low: Double
    let high: Double
    let logScale: Bool

    var display: String {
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
    @Published var controls: [Control] = []
    @Published var points: [Point] = []
    @Published var domain = "audio"
    @Published var note = 69
    @Published var held: Set<Int> = []
    @Published var live = false
    @Published var status = "Select an installed cartridge"
    @Published var peak = "—"
    @Published var rms = "—"

    private let runtime: String
    private let store: String
    private var player: AVAudioPlayer?
    private var stream: LiveAudio?

    init() {
        let args = CommandLine.arguments
        runtime = args.count > 1 ? args[1] : ""
        store = args.count > 2 ? args[2] : ""
    }

    private func run(_ args: [String]) throws -> [[String]] {
        guard !runtime.isEmpty, !store.isEmpty else {
            throw HostError(message: "Start using run.sh.")
        }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: runtime)
        process.arguments = args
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
            tiles = try run(["preview", "catalog", store]).compactMap { row in
                guard row.count == 6, row[0] == "tile" else { return nil }
                return Tile(id: row[1], release: row[2], title: row[3], icon: row[4], engine: row[5])
            }
            status = "\(tiles.count) installed cartridges"
        } catch { status = error.localizedDescription }
    }

    func select(_ tile: Tile) {
        do {
            let rows = try run(["preview", "describe", store, tile.id, tile.release])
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
            stop()
            selected = tile
            domain = first[1]
            controls = nextControls
            points = []
            peak = "—"
            rms = "—"
            status = "Ready — adjust controls and audition"
        } catch { status = error.localizedDescription }
    }

    func home() {
        stop()
        selected = nil
        points = []
        refresh()
    }

    func reset() {
        if let tile = selected { select(tile) }
    }

    func stop() {
        stream?.stop()
        stream = nil
        held.removeAll()
        live = false
        player?.stop()
        player = nil
    }

    func startLive() {
        guard let tile = selected else { return }
        stop()
        do {
            let session = try LiveAudio(runtime: runtime, store: store, tile: tile, cv: domain == "cv",
                command: { [weak self] in
                    guard let self else { return "block -" }
                    let keys = self.held.isEmpty ? "-" : self.held.sorted().map(String.init).joined(separator: ",")
                    let values = self.controls.map { "\($0.id)=\($0.normalized)" }.joined(separator: " ")
                    return "block " + keys + " " + values
                },
                report: { [weak self] points, peak, rms in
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
            status = "Live preview • tap pads to hold/release • edits apply during playback"
        } catch {
            status = error.localizedDescription
        }
    }

    func togglePad(_ key: Int) {
        if !live { startLive() }
        guard live else { return }
        if held.contains(key) { held.remove(key) }
        else { held.insert(key) }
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
    let accent = Color(red: 0.60, green: 0.94, blue: 0.76)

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
                    ScrollView {
                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12),
                                                count: geo.size.width > geo.size.height ? 4 : 2), spacing: 12) {
                            ForEach(model.tiles) { tile in
                                Button { model.select(tile) } label: {
                                    VStack(alignment: .leading, spacing: 14) {
                                        Image(systemName: tile.symbol).font(.system(size: 34)).foregroundStyle(accent)
                                        Text(tile.title).font(.headline)
                                        Text("CARTRIDGE / \(tile.release)").font(.system(size: 10, design: .monospaced))
                                            .foregroundStyle(.secondary)
                                    }
                                    .frame(maxWidth: .infinity, minHeight: 110, alignment: .leading)
                                    .padding(14)
                                    .background(Color(white: 0.08))
                                }.buttonStyle(.plain)
                            }
                        }
                    }
                }
                Spacer(minLength: 0)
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
                            if model.live { model.held.removeAll() }
                            else { model.startLive() }
                        }
                        Button(model.domain == "cv" ? "RUN GATE" : "AUDITION") { model.audition() }
                            .keyboardShortcut(.return)
                            .tint(accent)
                            .buttonStyle(.borderedProminent)
                    }
                }.font(.system(size: 12, weight: .medium, design: .monospaced))
            }
            .padding(22)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Color.black)
        .preferredColorScheme(.dark)
        .onAppear {
            NSApp.setActivationPolicy(.regular)
            NSApp.activate(ignoringOtherApps: true)
            model.refresh()
        }
        .onDisappear { model.stop() }
    }

    var waveformPanel: some View {
        VStack(alignment: .leading, spacing: 10) {
            Waveform(points: model.points, cv: model.domain == "cv")
            HStack {
                Text(model.domain == "cv" ? "GATE 500 ms / WINDOW 2 s" : "PEAK \(model.peak)  RMS \(model.rms)")
                Spacer()
                Text(model.live ? "21.3 ms / generated" : "0 — 2 s")
            }.font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    var controlPanel: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                ForEach($model.controls) { $control in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text(control.label)
                            Spacer()
                            Text(control.display).font(.system(size: 11, design: .monospaced))
                        }
                        Slider(value: $control.normalized, in: 0...1).tint(accent)
                    }
                }
                if model.domain != "cv" {
                    Stepper("MIDI NOTE  \(model.note)", value: $model.note, in: 36...84)
                }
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
                Text("Tap pads to latch notes or gates. Live edits are buffered; prepare-only controls reset effect history.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

@main
struct RovePreview: App {
    @StateObject private var model = PreviewModel()

    var body: some Scene {
        WindowGroup("ROVE OS — Cartridge Lab") {
            Root(model: model).frame(minWidth: 540, minHeight: 480)
        }
        .defaultSize(width: 960, height: 540)
    }
}
