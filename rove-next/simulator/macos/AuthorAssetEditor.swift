import AppKit
import SwiftUI

/// Offline asset panel. No live engine or installed cartridge is mutated.
struct AuthorAssetEditor: View {
    let runtime: String
    @Binding var draft: AuthorDraft
    @Binding var busy: Bool
    @Binding var message: String
    @State private var cycle = 0
    @State private var cycleFrames = 2048
    @State private var channel = "mix"
    @State private var previous: Int?
    @State private var brushRadius = 6.0
    @State private var brushStrength = 0.25
    @State private var fmVoice = 0
    @State private var fmField = "algorithm"
    @State private var fmValue = 0

    private var engine: String { draft.engine.id }
    private var header: String? { AuthorAsset.headers(engine).first }
    private var asset: AuthorAsset? { AuthorAsset.decode(draft.bankText, engine: engine) }
    private var wave: Bool { engine == "plaits_wavetable" }
    private var terrain: Bool { engine == "plaits_terrain" }
    private var fm: Bool { engine.hasPrefix("plaits_six_") }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("SYNTHESIS ASSETS").font(.headline)
            Text("Edit an independent draft; CHECK and EXPORT validate it with the Rust engine.")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Button("OPEN ASSET") { openAsset() }
                Button(wave ? "IMPORT WAV" : terrain ? "IMPORT PGM" : fm ? "IMPORT SYX" : "IMPORT LPC") {
                    importFile()
                }
                if wave || terrain {
                    Button("NEW") {
                        if let header {
                            apply(AuthorAsset(header: header, bytes: Array(repeating: 0, count: wave ? 8192 : 4096)))
                        }
                    }
                }
                Button("CLEAR") { draft.bankText = ""; message = "Factory asset selected." }
                    .disabled(draft.bankText.isEmpty)
            }.font(.system(size: 11, design: .monospaced))
            if wave {
                HStack {
                    Text("Input samples / cycle")
                    TextField("Frames", value: $cycleFrames, format: .number.grouping(.never)).frame(width: 80)
                    Picker("Channel", selection: $channel) {
                        Text("Mix").tag("mix"); Text("Left").tag("left"); Text("Right").tag("right")
                    }
                }
                if let asset { wavePanel(asset) }
            } else if terrain {
                if let asset { terrainPanel(asset) }
            } else if fm {
                if let asset { fmPanel(asset) }
            } else if let asset {
                Text(asset.header + " • " + String(asset.bytes.count) + " bytes").font(.caption)
                Text("Use the asset speech command to assemble ordered words and gaps, then open the resulting asset here.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            if asset == nil { Text("No custom asset attached.").foregroundStyle(.secondary) }
        }.disabled(busy)
    }

    private func apply(_ asset: AuthorAsset) {
        draft.bankText = asset.text
        if wave { draft.values["harmonics"] = 0.5 }
        else if terrain { draft.values["harmonics"] = 1.0; draft.values["morph"] = 0.5 }
        else if fm { draft.values["harmonics"] = (Double(fmVoice) + 0.5) / (32 * 1.02) }
        message = "Custom asset attached. CHECK or AUDITION to validate."
    }

    private func choose(_ prompt: String) -> URL? {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.message = prompt
        return panel.runModal() == .OK ? panel.url : nil
    }

    private func openAsset() {
        guard let url = choose("Choose a ROVE synthesis asset") else { return }
        do {
            let properties = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
            guard properties.isRegularFile == true, properties.isSymbolicLink != true,
                  let size = properties.fileSize, size <= 16416,
                  let asset = AuthorAsset.decode(try String(contentsOf: url, encoding: .utf8), engine: engine)
            else { throw HostError(message: "Invalid asset or wrong engine") }
            apply(asset)
        } catch { message = error.localizedDescription }
    }

    private func importFile() {
        guard let url = choose("Choose an input file for this synthesis engine") else { return }
        if wave && !(2...16384).contains(cycleFrames) { message = "Cycle length must be 2–16384 samples."; return }
        let mode = wave ? "wave" : terrain ? "terrain" : fm ? "fm" : "speech"
        let path = url.path
        let frames = String(cycleFrames), selectedChannel = channel
        transform(nil) { input, output in
            if mode == "wave" { return ["asset", "wave", "import", path, frames, selectedChannel, output] }
            if mode == "speech" { return ["asset", "speech", output, path, "0"] }
            return ["asset", mode, "import", path, output]
        }
    }

    private func transform(_ source: String?, args: @escaping (String, String) -> [String]) {
        guard !busy else { return }
        busy = true
        message = "Preparing custom asset…"
        let executable = runtime, expected = engine
        Task { @MainActor in
            let result = await Task.detached(priority: .userInitiated) {
                Result { () throws -> String in
                    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("rove-asset-" + UUID().uuidString)
                    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false,
                                                             attributes: [.posixPermissions: 0o700])
                    defer { try? FileManager.default.removeItem(at: folder) }
                    let input = folder.appendingPathComponent("input.asset")
                    let output = folder.appendingPathComponent("output.asset")
                    if let source { try Data(source.utf8).write(to: input, options: .withoutOverwriting) }
                    _ = try AuthorWorker.run(executable: executable, arguments: args(input.path, output.path),
                                             folder: folder, timeout: 30)
                    let data = try Data(contentsOf: output)
                    guard data.count <= 16416 else { throw HostError(message: "Invalid asset size") }
                    return String(decoding: data, as: UTF8.self)
                }
            }.value
            busy = false
            do {
                guard expected == engine, let asset = AuthorAsset.decode(try result.get(), engine: expected)
                else { throw HostError(message: "Invalid editor response") }
                apply(asset)
            } catch { message = error.localizedDescription }
        }
    }

    private func wavePanel(_ asset: AuthorAsset) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Stepper("Wave \(cycle + 1) / 64", value: $cycle, in: 0...63)
            Canvas { context, size in
                var line = Path()
                for i in 0..<128 {
                    let sample = Double(Int8(bitPattern: asset.bytes[cycle * 128 + i])) / 128
                    let p = CGPoint(x: size.width * CGFloat(i) / 127, y: size.height * CGFloat((1 - sample) / 2))
                    if i == 0 { line.move(to: p) } else { line.addLine(to: p) }
                }
                context.stroke(line, with: .color(.pink), lineWidth: 2)
            }
            .frame(height: 130)
            .background(Color(white: 0.08))
            .overlay {
                GeometryReader { geo in
                    Color.clear.contentShape(Rectangle()).gesture(
                        DragGesture(minimumDistance: 0).onChanged { value in
                            guard geo.size.width > 0, geo.size.height > 0,
                                  var edited = self.asset else { return }
                            let i = min(127, max(0, Int(value.location.x / geo.size.width * 127)))
                            let sample = min(127, max(-128, Int((1 - 2 * value.location.y / geo.size.height) * 128)))
                            let start = previous ?? i
                            let old = Int(Int8(bitPattern: edited.bytes[cycle * 128 + start]))
                            for j in min(start, i)...max(start, i) {
                                let t = start == i ? 1.0 : Double(j - start) / Double(i - start)
                                let v = Int((Double(old) + Double(sample - old) * t).rounded())
                                edited.bytes[cycle * 128 + j] = UInt8(bitPattern: Int8(clamping: v))
                            }
                            previous = i
                            draft.bankText = edited.text
                        }.onEnded { _ in previous = nil }
                    )
                }
            }
            HStack {
                Button("NORMALIZE") {
                    let n = String(cycle)
                    transform(draft.bankText) { input, output in ["asset", "wave", "normalize", input, n, output] }
                }
                Button("MORPH ALL") {
                    transform(draft.bankText) { input, output in ["asset", "wave", "morph", input, "0", "63", output] }
                }
            }
            Text("Draw directly on the waveform. Morph All interpolates between wave 1 and wave 64.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    private func terrainPanel(_ asset: AuthorAsset) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Canvas { context, size in
                let w = size.width / 64, h = size.height / 64
                for i in 0..<4096 {
                    let gray = Double(Int(Int8(bitPattern: asset.bytes[i])) + 128) / 255
                    let rect = CGRect(x: CGFloat(i % 64) * w, y: CGFloat(i / 64) * h, width: w, height: h)
                    context.fill(Path(rect), with: .color(Color(white: gray)))
                }
            }
            .frame(height: 220)
            .overlay {
                GeometryReader { geo in
                    Color.clear.contentShape(Rectangle()).gesture(
                        DragGesture(minimumDistance: 0).onChanged { value in
                            guard geo.size.width > 0, geo.size.height > 0,
                                  var edited = self.asset else { return }
                            let x = min(63, max(0, Int(value.location.x / geo.size.width * 64)))
                            let y = min(63, max(0, Int(value.location.y / geo.size.height * 64)))
                            for i in 0..<4096 {
                                let dx = Double(i % 64 - x), dy = Double(i / 64 - y)
                                let weight = max(0, 1 - sqrt(dx * dx + dy * dy) / brushRadius)
                                let old = Double(Int8(bitPattern: edited.bytes[i]))
                                let v = Int((old + brushStrength * weight * 128).rounded())
                                edited.bytes[i] = UInt8(bitPattern: Int8(clamping: v))
                            }
                            draft.bankText = edited.text
                        }
                    )
                }
            }
            HStack {
                Text("Radius"); Slider(value: $brushRadius, in: 1...32, step: 1)
                Text("Height"); Slider(value: $brushStrength, in: -1...1)
                Button("SMOOTH") {
                    transform(draft.bankText) { input, output in ["asset", "terrain", "smooth", input, output] }
                }
            }
        }
    }

    private func fmPanel(_ asset: AuthorAsset) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Picker("Patch", selection: $fmVoice) {
                ForEach(0..<32, id: \.self) { i in
                    let offset = 6 + i * 128 + 118
                    let name = String(decoding: asset.bytes[offset..<offset+10], as: UTF8.self)
                    Text("\(i + 1) • \(name)").tag(i)
                }
            }.onChange(of: fmVoice) { value in
                draft.values["harmonics"] = (Double(value) + 0.5) / (32 * 1.02)
            }
            HStack {
                TextField("Field (e.g. op1.output)", text: $fmField)
                TextField("Value", value: $fmValue, format: .number.grouping(.never)).frame(width: 70)
                Button("APPLY") {
                    let index = String(fmVoice), field = fmField, value = String(fmValue)
                    transform(draft.bankText) { input, output in
                        ["asset", "fm", "set", input, index, field, value, output]
                    }
                }
            }
            Text("Edit algorithm, feedback, or op1…op6 fields. Invalid fields and ranges are rejected by the shared DX7 codec.")
                .font(.caption).foregroundStyle(.secondary)
        }
    }
}
