import AppKit
import SwiftUI
import AVFoundation

struct SamplerStudio: View {
    let runtime: String
    let store: String
    @Environment(\.dismiss) private var dismiss
    @State private var draft = SampleBankDraft()
    @State private var assets: [SampleAsset] = []
    @State private var selectedAsset: String?
    @State private var selectedZone: UUID?
    @State private var waveform: SampleWaveform?
    @State private var waveformAsset: SampleAsset?
    @State private var importID = "sample"
    @State private var busy = false
    @State private var status = "Import a WAV or choose an existing asset."
    @State private var page = 0
    @State private var note = 60
    @State private var player: AVAudioPlayer?

    private var media: String {
        URL(fileURLWithPath: store).deletingLastPathComponent().appendingPathComponent("media").path
    }

    private var asset: SampleAsset? { assets.first { $0.id == selectedAsset } }
    private var zoneIndex: Int? { draft.zones.firstIndex { $0.id == selectedZone } }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("SAMPLER / BANK STUDIO").font(.system(.title2, design: .monospaced))
                Spacer()
                Text("\(draft.zones.count)/16 ZONES").font(.caption.monospaced())
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    switch page {
                    case 0: library
                    case 1: zones
                    default: identity
                    }
                }.frame(maxWidth: .infinity, alignment: .leading)
            }.disabled(busy)
            Text(status).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            if busy { ProgressView().controlSize(.small) }
            Picker("Surface", selection: $page) {
                Text("MEDIA").tag(0)
                Text("ZONES").tag(1)
                Text("RELEASE").tag(2)
            }.pickerStyle(.segmented).disabled(busy)
            HStack {
                Button("CLOSE") { player?.stop(); dismiss() }.disabled(busy)
                Button("STOP AUDITION") { player?.stop(); player = nil }
                Spacer()
                Button("AUDITION") { build("audition") }.disabled(busy || draft.source() == nil)
                Button("EXPORT") { export() }.disabled(busy || draft.source() == nil)
                Button("TEST & INSTALL") { build("install") }
                    .buttonStyle(.borderedProminent).disabled(busy || draft.source() == nil)
            }.font(.system(size: 12, design: .monospaced))
        }
        .padding(22).frame(minWidth: 620, minHeight: 520)
        .background(Color.black).preferredColorScheme(.dark)
        .interactiveDismissDisabled(busy)
        .onAppear { refresh() }
        .onDisappear { player?.stop() }
    }

    private var library: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                TextField("Asset ID", text: $importID)
                Button("IMPORT WAV") { chooseImport() }.disabled(!SampleBankDraft.validID(importID))
                Button("REFRESH") { refresh() }
            }
            Picker("Media asset", selection: $selectedAsset) {
                Text("Select sample").tag(nil as String?)
                ForEach(assets) { item in
                    Text("\(item.id) / \(item.rate) Hz / \(item.frames) frames").tag(Optional(item.id))
                }
            }
            HStack {
                Button("WAVEFORM") { if let asset { loadWaveform(asset) } }.disabled(asset == nil)
                Button("ADD ZONE") {
                    if let asset, draft.zones.count < 16 {
                        let zone = SampleZone(asset: asset)
                        draft.zones.append(zone)
                        selectedZone = zone.id
                        page = 1
                        loadWaveform(asset)
                    }
                }.disabled(asset == nil || draft.zones.count >= 16)
            }
            if let item = waveformAsset, let waveform, item == asset {
                waveView(waveform, loop: nil)
                Text("\(item.frames) frames / \(Double(item.frames) / Double(item.rate), specifier: "%.3f") s")
                    .font(.caption.monospaced())
            }
            Text("Imports are create-only. Use a new asset ID instead of replacing existing media.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private var zones: some View {
        VStack(alignment: .leading, spacing: 10) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack {
                    ForEach(Array(draft.zones.enumerated()), id: \.element.id) { index, zone in
                        Button("\(index + 1) / \(zone.asset.id)") {
                            selectedZone = zone.id
                            loadWaveform(zone.asset)
                        }.tint(selectedZone == zone.id ? .cyan : .gray)
                    }
                }
            }
            if let index = zoneIndex {
                zoneDetail($draft.zones[index])
                Button("REMOVE ZONE", role: .destructive) {
                    draft.zones.remove(at: index)
                    selectedZone = draft.zones.first?.id
                    waveform = nil
                    waveformAsset = nil
                }
            } else {
                Text("Add a zone from MEDIA.").foregroundStyle(.secondary)
            }
        }
    }

    private func zoneDetail(_ zone: Binding<SampleZone>) -> some View {
        let value = zone.wrappedValue
        return VStack(alignment: .leading, spacing: 10) {
            Text(value.asset.id.uppercased()).font(.headline)
            if let waveform, waveformAsset == value.asset {
                waveView(waveform, loop: value.mode == "loop"
                         ? (Double(value.start) / Double(value.asset.frames),
                            Double(value.end) / Double(value.asset.frames)) : nil)
            }
            Button("REFRESH WAVEFORM") { loadWaveform(value.asset) }
            HStack {
                intField("Root", zone.root)
                intField("Low key", zone.low)
                intField("High key", zone.high)
            }
            HStack {
                intField("Low velocity", zone.velocityLow)
                intField("High velocity", zone.velocityHigh)
            }
            HStack {
                numberField("Cents", zone.cents)
                numberField("Gain", zone.gain)
                numberField("Pan", zone.pan)
            }
            HStack {
                numberField("Attack ms", zone.attack)
                numberField("Release ms", zone.release)
            }
            Picker("Playback", selection: zone.mode) {
                Text("GATE").tag("gate")
                Text("ONE SHOT").tag("oneshot")
                Text("SUSTAIN LOOP").tag("loop")
            }.pickerStyle(.segmented)
            if value.mode == "loop" {
                HStack {
                    intField("Start frame", zone.start)
                    intField("End frame", zone.end)
                }
                Text("Valid interval: 0 ≤ start < end ≤ \(value.asset.frames)")
                    .font(.caption.monospaced())
            }
            if !value.valid { Text("Check zone ranges before exporting.").foregroundStyle(.orange) }
        }
    }

    private func intField(_ label: String, _ binding: Binding<Int>) -> some View {
        VStack(alignment: .leading) {
            Text(label).font(.caption)
            TextField(label, value: binding, format: .number.grouping(.never))
        }
    }

    private func numberField(_ label: String, _ binding: Binding<Double>) -> some View {
        VStack(alignment: .leading) {
            Text(label).font(.caption)
            TextField(label, value: binding, format: .number)
        }
    }

    private var identity: some View {
        VStack(alignment: .leading, spacing: 12) {
            TextField("Title", text: $draft.title)
            TextField("Package ID", text: $draft.id)
            intField("Release", $draft.release)
            HStack {
                Text("Global gain")
                Slider(value: $draft.gain, in: 0...1)
                Text(draft.gain, format: .number.precision(.fractionLength(2))).monospacedDigit()
            }
            intField("Audition MIDI note (0–127)", $note)
            Text("Test & Install publishes a new immutable cartridge release. Existing running versions stay unchanged. Exported packages reference this media library.")
                .font(.caption).foregroundStyle(.secondary)
            if draft.source() == nil { Text("Check identity, zone ranges and sample budget.").foregroundStyle(.orange) }
        }
    }

    private func waveView(_ wave: SampleWaveform, loop: (Double, Double)?) -> some View {
        Canvas { context, size in
            if let loop, loop.0.isFinite, loop.1.isFinite, loop.0 >= 0, loop.1 <= 1, loop.0 < loop.1 {
                let rect = CGRect(x: size.width * loop.0, y: 0,
                                  width: size.width * (loop.1 - loop.0), height: size.height)
                context.fill(Path(rect), with: .color(.cyan.opacity(0.16)))
            }
            var path = Path()
            let middle = size.height / 2
            for (index, point) in wave.points.enumerated() {
                let x = size.width * (Double(index) + 0.5) / Double(wave.points.count)
                path.move(to: CGPoint(x: x, y: middle - point.1 * middle))
                path.addLine(to: CGPoint(x: x, y: middle - point.0 * middle))
            }
            context.stroke(path, with: .color(.cyan), lineWidth: 1)
        }.frame(height: 130).background(Color(white: 0.08))
    }

    private func perform(_ operation: @escaping () throws -> [[String]],
                         success: @escaping ([[String]]) -> Void) {
        guard !busy else { return }
        busy = true
        status = "Working in independent runtime process…"
        Task { @MainActor in
            let result = await Task.detached(priority: .utility) { Result { try operation() } }.value
            busy = false
            do { success(try result.get()) }
            catch { status = error.localizedDescription }
        }
    }

    private func refresh() {
        let executable = runtime, root = media
        perform({ try PreviewModel.invoke(runtime: executable, args: ["media", "list", root]) }) { rows in
            let next = rows.compactMap(SampleAsset.parse)
            guard next.count == rows.count, next.count <= 1024,
                  Set(next.map(\.id)).count == next.count else { status = "Invalid media catalog"; return }
            assets = next
            if !assets.contains(where: { $0.id == selectedAsset }) { selectedAsset = nil }
            status = "\(assets.count) validated media assets"
        }
    }

    private func chooseImport() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        let id = importID
        panel.begin { response in
            if response == .OK, let url = panel.url {
                Task { @MainActor in
                    let executable = runtime, root = media
                    perform({ try PreviewModel.invoke(runtime: executable,
                        args: ["media", "import", root, id, url.path]) }) { rows in
                        guard rows.count == 1, let imported = SampleAsset.parse(rows[0]) else {
                            status = "Unexpected import response"; return
                        }
                        selectedAsset = imported.id
                        refresh()
                    }
                }
            }
        }
    }

    private func loadWaveform(_ asset: SampleAsset) {
        waveform = nil
        waveformAsset = nil
        let executable = runtime, root = media
        perform({ try PreviewModel.invoke(runtime: executable,
            args: ["media", "waveform", root, asset.id, asset.checksum]) }) { rows in
            guard let parsed = SampleWaveform.parse(rows, asset: asset) else {
                status = "Invalid waveform response"; return
            }
            waveform = parsed
            waveformAsset = asset
            status = "Waveform verified against asset checksum"
        }
    }

    private func export() {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = draft.id + "-" + String(draft.release) + ".roveapp"
        panel.begin { response in
            if response == .OK, let url = panel.url {
                Task { @MainActor in build("export", destination: url) }
            }
        }
    }

    private func build(_ action: String, destination: URL? = nil) {
        guard let source = draft.source(), (0...127).contains(note) else {
            status = "Invalid draft or audition note"; return
        }
        let executable = runtime, target = store, key = String(note)
        // Each audition/export uses a private temporary source; the runtime
        // validates and tests the actual package before immutable publication.
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent("rove-sampler-" + UUID().uuidString)
        let input = temp.appendingPathComponent("draft.rovesource")
        let package = destination ?? temp.appendingPathComponent("draft.roveapp")
        let audio = temp.appendingPathComponent("audition.wav")
        player?.stop()
        perform({
            try FileManager.default.createDirectory(at: temp, withIntermediateDirectories: false)
            do {
                try source.write(to: input, atomically: true, encoding: .utf8)
                if action == "audition" {
                    return try PreviewModel.invoke(runtime: executable,
                        args: ["author", "audition", input.path, key, audio.path])
                }
                let report = try PreviewModel.invoke(runtime: executable,
                    args: ["author", "export", input.path, package.path])
                if action == "install" {
                    return try PreviewModel.invoke(runtime: executable,
                        args: ["author", "deploy", target, package.path])
                }
                return report
            } catch {
                try? FileManager.default.removeItem(at: temp)
                throw error
            }
        }) { rows in
            defer { try? FileManager.default.removeItem(at: temp) }
            if action == "audition" {
                do {
                    player = try AVAudioPlayer(data: Data(contentsOf: audio))
                    player?.play()
                    status = "Independent sample audition"
                } catch { status = error.localizedDescription }
            } else if action == "install" {
                guard let last = rows.last, last.count == 3, last[0] == "installed" else {
                    status = "Unexpected install result; refresh library"; return
                }
                status = "Tested and installed \(last[1])@\(last[2]). Close Studio to refresh."
            } else {
                status = "Tested and exported \(package.lastPathComponent)"
            }
        }
    }
}


/// A catalog row retains the immutable bank identity, not merely its title.
struct FmLibraryVoice: Identifiable, Hashable, Sendable {
    let bank: String?
    let checksum: String?
    let index: Int
    let algorithm: Int?
    let name: String

    var id: String {
        if let bank, let checksum { return "\(bank):\(checksum):\(index)" }
        return "factory:\(index)"
    }

    var sourceLabel: String { bank ?? "FACTORY" }

    static func parse(_ row: [String]) -> FmLibraryVoice? {
        if row.count == 3, row[0] == "factory", let index = Int(row[1]),
           (0..<8).contains(index), row[2].utf8.count <= 10 {
            return FmLibraryVoice(bank: nil, checksum: nil, index: index,
                                  algorithm: nil, name: row[2])
        }
        guard row.count == 6, row[0] == "patch",
              SampleBankDraft.validID(row[1]), row[2].utf8.count == 16,
              UInt64(row[2], radix: 16) != nil,
              let index = Int(row[3]), (0..<32).contains(index),
              let algorithm = Int(row[4]), (1...32).contains(algorithm),
              row[5].utf8.count <= 10 else { return nil }
        return FmLibraryVoice(bank: row[1], checksum: row[2], index: index,
                              algorithm: algorithm, name: row[5])
    }

    func cartridgeArgs(root: String, appID: String, path: String) -> [String] {
        if let bank, let checksum {
            return ["fm", "library", "cartridge", root, bank, checksum,
                    String(index), appID, path]
        }
        return ["fm", "factory", "cartridge", String(index), appID, path]
    }
}

/// Independent authoring surface; replacement is restricted to suspended instances.
struct FmLibraryStudio: View {
    let runtime: String
    let store: String
    var loadIntoSuspended: ((FmLibraryVoice, @escaping (FmLoadReply) -> Void) -> Bool)? = nil
    @Environment(\.dismiss) private var dismiss
    @State private var voices: [FmLibraryVoice] = []
    @State private var selection: FmLibraryVoice.ID?
    @State private var query = ""
    @State private var source = 0
    @State private var importID = "dx_bank"
    @State private var appID = "my_fm"
    @State private var note = 60
    @State private var busy = false
    @State private var status = "Loading FM catalog…"
    @State private var player: AVAudioPlayer?

    private var library: String {
        URL(fileURLWithPath: store).deletingLastPathComponent()
            .appendingPathComponent("fm-library").path
    }

    private var selected: FmLibraryVoice? { voices.first { $0.id == selection } }

    private var filtered: [FmLibraryVoice] {
        voices.filter { voice in
            (source == 0 || (source == 1 && voice.bank == nil) || (source == 2 && voice.bank != nil))
                && (query.isEmpty || voice.name.localizedCaseInsensitiveContains(query)
                    || voice.sourceLabel.localizedCaseInsensitiveContains(query))
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("FM SIX / PATCH LIBRARY").font(.system(.title2, design: .monospaced))
                Spacer()
                Text("\(voices.count) VOICES").font(.caption.monospaced())
            }
            HStack {
                TextField("Bank ID", text: $importID)
                Button("IMPORT SYSEX") { chooseImport() }
                    .disabled(!SampleBankDraft.validID(importID))
                Button("REFRESH") { refresh() }
            }.disabled(busy)
            Picker("Source", selection: $source) {
                Text("ALL").tag(0)
                Text("FACTORY").tag(1)
                Text("IMPORTED").tag(2)
            }.pickerStyle(.segmented)
            TextField("Search patch or bank name", text: $query)
            let matches = filtered
            ScrollView {
                LazyVStack(spacing: 5) {
                    ForEach(Array(matches.prefix(256))) { voice in
                        Button {
                            player?.stop()
                            selection = voice.id
                        } label: {
                            HStack {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(voice.name.isEmpty ? "UNTITLED" : voice.name).font(.headline)
                                    Text("\(voice.sourceLabel) / SLOT \(voice.index + 1)")
                                        .font(.caption.monospaced()).foregroundStyle(.secondary)
                                }
                                Spacer()
                                if let algorithm = voice.algorithm {
                                    Text("ALG \(algorithm)").font(.caption.monospaced())
                                }
                            }.padding(9).background(selection == voice.id ? Color.cyan.opacity(0.18) : Color(white: 0.08))
                        }.buttonStyle(.plain)
                    }
                }
            }.disabled(busy)
            if matches.count > 256 {
                Text("Showing first 256 of \(matches.count) results. Refine the search.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            if let voice = selected {
                Text("SELECTED / \(voice.name.isEmpty ? "UNTITLED" : voice.name) • \(voice.sourceLabel)")
                    .font(.caption.monospaced()).foregroundStyle(.cyan)
            }
            HStack {
                TextField("New cartridge ID", text: $appID)
                Stepper("MIDI NOTE \(note)", value: $note, in: 0...127)
            }.disabled(busy)
            Text(status).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            if busy { ProgressView().controlSize(.small) }
            HStack {
                Button("CLOSE") { player?.stop(); dismiss() }.disabled(busy)
                Button("STOP") { player?.stop(); player = nil }
                Spacer()
                Button("AUDITION") { audition() }.disabled(busy || selected == nil)
                if let loadIntoSuspended {
                    Button("LOAD INTO SUSPENDED") {
                        guard let voice = selected else { return }
                        player?.stop()
                        busy = true
                        status = "Waiting for host confirmation…"
                        let accepted = loadIntoSuspended(voice) { reply in
                            busy = false
                            switch reply {
                            case .loaded:
                                dismiss()
                            case .rejected(let reason):
                                status = "Load rejected: " + reason
                            case .uncertain:
                                status = "Load not confirmed. Close and inspect the target before retrying."
                            }
                        }
                        if !accepted {
                            busy = false
                            status = "Target changed or host busy. Close and reopen the focused library."
                        }
                    }.disabled(busy || selected == nil)
                    .help("Replace numeric patch settings, preserving gain. Resume explicitly.")
                }
                Button("EXPORT") { chooseExport() }.disabled(!canPublish)
                Button("TEST & INSTALL") { publish(destination: nil) }
                    .buttonStyle(.borderedProminent).disabled(!canPublish)
            }.font(.system(size: 12, design: .monospaced))
        }
        .padding(22).frame(minWidth: 620, minHeight: 540)
        .background(Color.black).preferredColorScheme(.dark)
        .interactiveDismissDisabled(busy)
        .onAppear { refresh() }
        .onDisappear { player?.stop() }
    }

    private var canPublish: Bool {
        !busy && selected != nil && SampleBankDraft.validID(appID)
    }

    private func perform<T: Sendable>(_ operation: @escaping @Sendable () throws -> T,
                                      success: @escaping (T) -> Void) {
        guard !busy else { return }
        busy = true
        status = "Independent FM runtime operation…"
        Task { @MainActor in
            let result = await Task.detached(priority: .utility) { Result { try operation() } }.value
            busy = false
            do { success(try result.get()) }
            catch { status = error.localizedDescription }
        }
    }

    private func refresh() {
        let executable = runtime, root = library
        perform({
            let factory = try PreviewModel.invoke(runtime: executable, args: ["fm", "factory", "list"])
            let imported = try PreviewModel.invoke(runtime: executable, args: ["fm", "library", "search", root, ""])
            let rows = factory + imported
            let next = rows.compactMap(FmLibraryVoice.parse)
            guard factory.count == 8, imported.count <= 16384, next.count == rows.count,
                  Set(next.map(\.id)).count == next.count else {
                throw HostError(message: "Invalid FM catalog response")
            }
            return next
        }) { next in
            voices = next
            if !voices.contains(where: { $0.id == selection }) { selection = nil }
            status = "\(next.count) validated voices • immutable imported banks"
        }
    }

    private func chooseImport() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.message = "Import a single DX7 voice or 32-voice bank"
        let id = importID
        panel.begin { response in
            if response == .OK, let url = panel.url {
                Task { @MainActor in
                    let executable = runtime, root = library
                    perform({ try PreviewModel.invoke(runtime: executable,
                        args: ["fm", "library", "import", root, id, url.path]) }) { rows in
                        guard rows.count == 1, rows[0].count == 4, rows[0][0] == "bank",
                              rows[0][1] == id else { status = "Unexpected import response"; return }
                        refresh()
                    }
                }
            }
        }
    }

    private func audition() {
        guard let voice = selected else { return }
        let executable = runtime, root = library, key = String(note)
        player?.stop()
        player = nil
        perform({
            let folder = FileManager.default.temporaryDirectory.appendingPathComponent("rove-fm-" + UUID().uuidString)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false,
                                                     attributes: [.posixPermissions: 0o700])
            defer { try? FileManager.default.removeItem(at: folder) }
            let wav = folder.appendingPathComponent("audition.wav")
            if let bank = voice.bank, let checksum = voice.checksum {
                _ = try PreviewModel.invoke(runtime: executable,
                    args: ["fm", "library", "audition", root, bank, checksum, String(voice.index), key, wav.path])
            } else {
                let syx = folder.appendingPathComponent("factory.syx")
                _ = try PreviewModel.invoke(runtime: executable,
                    args: ["fm", "factory", "export", String(voice.index), syx.path])
                _ = try PreviewModel.invoke(runtime: executable,
                    args: ["fm", "audition", syx.path, "0", key, wav.path])
            }
            return try Data(contentsOf: wav)
        }) { data in
            do {
                player = try AVAudioPlayer(data: data)
                status = player?.play() == true ? "Playing independent three-second audition" : "Could not start audition"
            } catch { status = error.localizedDescription }
        }
    }

    private func chooseExport() {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = appID + ".roveapp"
        panel.begin { response in
            if response == .OK, let url = panel.url {
                Task { @MainActor in publish(destination: url) }
            }
        }
    }

    private func publish(destination: URL?) {
        guard canPublish, let voice = selected else { return }
        let executable = runtime, root = library, target = store, id = appID
        player?.stop()
        perform({
            let folder = FileManager.default.temporaryDirectory.appendingPathComponent("rove-fm-" + UUID().uuidString)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false,
                                                     attributes: [.posixPermissions: 0o700])
            defer { try? FileManager.default.removeItem(at: folder) }
            let package = destination ?? folder.appendingPathComponent("draft.roveapp")
            guard package.pathExtension == "roveapp" else {
                throw HostError(message: "Choose a .roveapp destination")
            }
            _ = try PreviewModel.invoke(runtime: executable,
                args: voice.cartridgeArgs(root: root, appID: id, path: package.path))
            if destination != nil { return "Tested and exported " + package.lastPathComponent }
            let rows = try PreviewModel.invoke(runtime: executable,
                args: ["author", "deploy", target, package.path])
            guard let last = rows.last, last.count == 3, last[0] == "installed",
                  last[1] == id else {
                throw HostError(message: "Unexpected deployment reply; refresh the cartridge library")
            }
            return "Tested and installed \(last[1])@\(last[2]). Close the library to refresh."
        }) { message in status = message }
    }
}
