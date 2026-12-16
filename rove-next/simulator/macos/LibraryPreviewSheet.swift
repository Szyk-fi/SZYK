import SwiftUI
import AVFoundation

/// Read-only preview sheet. Only its explicit confirm closure can load a
/// cartridge; inspection and audition run on independent copied releases.
struct LibraryPreviewSheet: View {
    let title: String
    let path: [String]
    let preview: LibraryPreview
    let historyKey: String?
    let presetSource: LibraryPresetSource?
    let canConfirm: Bool
    let back: () -> Void
    let confirm: (Data?) -> Void

    @State private var inspection: LibraryInspection?
    @State private var rendered: LibraryRender?
    @State private var player: AVAudioPlayer?
    @State private var status = ""
    @State private var inspecting = false
    @State private var auditioning = false
    @State private var request = 0
    @State private var note = 60
    @State private var presetSnapshot: Data?

    private var release: LibraryRelease? { LibraryRelease(presetSource?.releaseKey ?? historyKey) }
    private var readyToConfirm: Bool {
        canConfirm && (presetSource == nil || (presetSnapshot != nil && inspection != nil))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .top, spacing: 16) {
                Image(systemName: preview.symbol)
                    .font(.system(size: 38, weight: .light))
                    .foregroundStyle(.cyan)
                    .frame(width: 76, height: 76)
                    .background(Color(white: 0.12))
                VStack(alignment: .leading, spacing: 6) {
                    Text(title).font(.title2.bold())
                    Text(path.joined(separator: " / "))
                        .font(.caption).foregroundStyle(.secondary)
                    Text(preview.summary).fixedSize(horizontal: false, vertical: true)
                }
            }
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(preview.facts, id: \.self) { fact in
                        Text(fact).font(.caption.monospaced()).foregroundStyle(.secondary)
                    }
                    if inspecting {
                        ProgressView("Inspecting installed release…")
                    }
                    if let inspection {
                        interfacePreview(inspection)
                        if let resources = inspection.resources {
                            resourcePreview(resources)
                        }
                    }
                    if let rendered {
                        Waveform(points: rendered.points.map { Point(low: $0.0, high: $0.1) },
                                 cv: rendered.domain == "cv")
                            .frame(height: 140)
                        if rendered.domain == "audio" {
                            Text(String(format: "Protected render • peak %.3f • RMS %.3f", rendered.peak, rendered.rms))
                                .font(.caption.monospaced())
                        } else {
                            Text("Control-signal preview • no audio playback").font(.caption)
                        }
                    }
                    if !status.isEmpty {
                        Text(status).font(.caption).foregroundStyle(.secondary)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Divider()
            if release != nil {
                HStack {
                    Picker("Note", selection: $note) {
                        ForEach([48, 60, 69, 72], id: \.self) { key in
                            Text([48: "C3", 60: "C4", 69: "A4", 72: "C5"][key] ?? String(key)).tag(key)
                        }
                    }.frame(width: 140)
                    Button(auditioning ? "Rendering…" : "Audition") {
                        player?.stop()
                        player = nil
                        request += 1
                    }.disabled(auditioning || inspecting || inspection == nil || !canConfirm)
                    Button("Stop") { player?.stop(); player = nil }
                        .disabled(player == nil)
                }
                Text(presetSource == nil ? "Two-second factory-state test. Does not change the active patch."
                    : "Two-second saved-sound test. Does not change the active patch.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            HStack {
                Button("Back") { player?.stop(); back() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button(preview.action) { confirmSelection() }
                    .buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
                    .disabled(!readyToConfirm)
            }
        }
        .padding(22).frame(width: 480, height: 620)
        .preferredColorScheme(.dark)
        .task { await inspect() }
        .task(id: request) {
            if request != 0 { await audition() }
        }
        .onDisappear { player?.stop(); player = nil }
    }

    private func interfacePreview(_ inspection: LibraryInspection) -> some View {
        let layout = inspection.layout
        let first = layout.pages.first
        let keys = first?.controls ?? inspection.labels.keys.sorted()
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(presetSource == nil ? "FACTORY INTERFACE" : "SAVED SOUND INTERFACE").font(.caption.bold())
                Spacer()
                Text("\(inspection.labels.count) controls • \(max(1, layout.pages.count)) pages")
                    .font(.caption).foregroundStyle(.secondary)
            }
            if !layout.artwork.isEmpty {
                ArtworkCanvas(shapes: layout.artwork, values: inspection.values)
                    .frame(height: 150)
            }
            Text(first?.title ?? "Controls")
                .font(.caption).foregroundStyle(CartridgePalette.accent(layout.theme))
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                ForEach(Array(keys.prefix(8)), id: \.self) { key in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(inspection.labels[key] ?? key).font(.caption).lineLimit(1)
                        ProgressView(value: inspection.values[key] ?? 0)
                            .tint(CartridgePalette.accent(layout.theme))
                    }
                }
            }
            if keys.count > 8 {
                Text("+ \(keys.count - 8) more on this page").font(.caption).foregroundStyle(.secondary)
            }
            if layout.pages.count > 1 {
                Text(layout.pages.map(\.title).joined(separator: " / "))
                    .font(.caption2).foregroundStyle(.secondary)
            }
        }.padding(12).background(Color(white: 0.09))
    }

    private func resourcePreview(_ resources: LibraryResources) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("CAPABILITIES & RESOURCE RESERVATION").font(.caption.bold())
            HStack {
                Label(resources.audioInput ? "Audio input" : "No audio input",
                      systemImage: resources.audioInput ? "checkmark.circle" : "minus.circle")
                Spacer()
                Label(resources.noteInput ? "Note input" : "No note input",
                      systemImage: resources.noteInput ? "checkmark.circle" : "minus.circle")
            }.font(.caption)
            Text("Audio output: " + (resources.audioOutput ? "Yes" : "No"))
            Text("Signal ports: \(resources.signalInputs) in / \(resources.signalOutputs) out")
            Text("\(resources.controls) controls • \(resources.actions) actions")
            Divider()
            Text("Accounted RAM: " + ByteCountFormatter.string(
                fromByteCount: Int64(clamping: resources.reservedBytes), countStyle: .memory))
            if resources.knownNativeBytes > 0 {
                Text("Known native storage: " + ByteCountFormatter.string(
                    fromByteCount: Int64(clamping: resources.knownNativeBytes), countStyle: .memory))
            } else {
                Text("Native storage: not separately accounted")
            }
            Text("Interpreter instructions/frame: \(resources.instructionsPerFrame)")
            Text("Partial reservation at the target configuration, not measured RAM or CPU load.")
                .font(.caption2).foregroundStyle(.secondary)
        }.font(.caption).padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color(white: 0.09))
    }

    @MainActor private func confirmSelection() {
        guard readyToConfirm else { return }
        if let source = presetSource {
            do {
                guard try LibraryPreviewWorker.snapshotPreset(source.url) == presetSnapshot else {
                    throw AuthorWorkerError.failed("Saved sound changed. Reopen its preview before loading.")
                }
            } catch {
                status = error.localizedDescription
                presetSnapshot = nil
                inspection = nil
                player?.stop()
                player = nil
                return
            }
        }
        player?.stop()
        confirm(presetSnapshot)
    }

    @MainActor private func inspect() async {
        guard let release else { return }
        let args = CommandLine.arguments
        guard args.count > 2 else { return }
        inspecting = true
        defer { inspecting = false }
        let runtime = args[1], store = args[2]
        do {
            let source = presetSource
            let (result, snapshot) = try await Task.detached(priority: .utility) {
                let snapshot = try source.map { try LibraryPreviewWorker.snapshotPreset($0.url) }
                let result = try LibraryPreviewWorker.inspect(runtime: runtime, store: store,
                                                              release: release, preset: snapshot)
                return (result, snapshot)
            }.value
            guard !Task.isCancelled else { return }
            inspection = result
            presetSnapshot = snapshot
        } catch {
            if !Task.isCancelled { status = error.localizedDescription }
        }
    }

    @MainActor private func audition() async {
        guard let release, inspection != nil else { return }
        let args = CommandLine.arguments
        guard args.count > 2 else { return }
        let runtime = args[1], store = args[2], key = note, snapshot = presetSnapshot
        auditioning = true
        status = ""
        defer { auditioning = false }
        do {
            let result = try await Task.detached(priority: .utility) {
                try LibraryPreviewWorker.render(runtime: runtime, store: store, release: release,
                                                note: key, preset: snapshot)
            }.value
            guard !Task.isCancelled else { return }
            rendered = result
            if let data = result.audio {
                let audio = try AVAudioPlayer(data: data)
                audio.volume = 0.35
                guard audio.prepareToPlay(), audio.play() else {
                    throw AuthorWorkerError.failed("Preview audio could not start")
                }
                player = audio
            }
        } catch {
            if !Task.isCancelled { status = error.localizedDescription }
        }
    }
}
