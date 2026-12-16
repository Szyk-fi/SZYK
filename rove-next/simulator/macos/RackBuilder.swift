import SwiftUI

struct RackBuilder: View {
    let packages: [RackPackage]
    let engineByRelease: [String: String]
    let publish: ([String]) -> String?
    @Environment(\.dismiss) private var dismiss
    @State private var draft = RackDraft()
    @State private var packageID = ""
    @State private var kind = RouteKind.audio
    @State private var from: Int?
    @State private var to: Int?
    @State private var source = ""
    @State private var target = ""
    @State private var depth = 1.0
    @State private var delayed = false
    @State private var message = "Add cartridges, connect ports and choose the output."

    private var sources: [DraftModule] {
        draft.modules.filter { module in
            switch kind {
            case .audio: return module.package.audioOut
            case .cv: return !module.package.outputs.isEmpty
            case .modulation: return module.package.outputs.contains { $0.kind == "Cv" }
            }
        }
    }
    private var destinations: [DraftModule] {
        draft.modules.filter { module in
            switch kind {
            case .audio: return module.package.audioIn
            case .cv: return !module.package.inputs.isEmpty
            case .modulation: return !module.package.targets.isEmpty
            }
        }
    }
    private var sourcePorts: [RackPort] {
        let ports = draft.modules.first { $0.id == from }?.package.outputs ?? []
        return kind == .modulation ? ports.filter { $0.kind == "Cv" } : ports
    }
    private var targetPorts: [String] {
        guard let p = draft.modules.first(where: { $0.id == to })?.package else { return [] }
        if kind == .modulation { return p.targets }
        guard let type = sourcePorts.first(where: { $0.name == source })?.kind else { return [] }
        return p.inputs.filter { $0.kind == type }.map(\.name)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("PATCH / NEW ARRANGEMENT").font(.system(.title2, design: .monospaced))
                Spacer()
                Text("\(draft.modules.count)/16").foregroundStyle(.secondary)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    HStack {
                        LibraryPicker(label: "Installed release", choices: packages.map { p in
                            let domain = p.audioIn ? "Effects" : p.audioOut ? "Instruments" : "Modulation & utilities"
                            let path = engineByRelease[p.id].map(LibraryIndex.engine) ?? [domain, "Other"]
                            return LibraryChoice(value: p.id, title: p.title, path: path,
                                                 detail: "v" + p.release + " / " + p.package,
                                                 historyKey: "cartridge:" + p.id,
                                                 preview: .cartridge(engine: engineByRelease[p.id] ?? p.package,
                                                     symbol: "waveform", release: p.release, action: "Select",
                                                     facts: ["Audio input: " + (p.audioIn ? "Yes" : "No"),
                                                             "Audio output: " + (p.audioOut ? "Yes" : "No"),
                                                             "\(p.inputs.count) signal inputs · \(p.outputs.count) signal outputs",
                                                             "\(p.targets.count) modulation targets"]))
                        }, selection: $packageID.librarySelection)
                        Button("ADD") {
                            if let p = packages.first(where: { $0.id == packageID }), draft.add(p) {
                                message = "Added \(p.title)"
                            } else { message = "Choose a cartridge; maximum 16 modules." }
                        }.disabled(packageID.isEmpty || draft.modules.count >= 16)
                    }
                    ForEach(draft.modules) { module in
                        HStack {
                            Text(module.label).font(.system(.body, design: .monospaced))
                            Spacer()
                            Text("v\(module.package.release)").foregroundStyle(.secondary)
                            Button("REMOVE") {
                                draft.remove(module.id)
                                clearEndpoints()
                            }
                        }.padding(8).background(Color(white: 0.1))
                    }
                    Divider()
                    Text("CONNECT").font(.system(.headline, design: .monospaced))
                    Picker("Signal type", selection: Binding(
                        get: { kind }, set: { kind = $0; clearEndpoints() }
                    )) {
                        Text("AUDIO").tag(RouteKind.audio)
                        Text("CV / GATE").tag(RouteKind.cv)
                        Text("MODULATION").tag(RouteKind.modulation)
                    }.pickerStyle(.segmented)
                    Picker("From", selection: Binding(
                        get: { from }, set: { from = $0; source = ""; target = "" }
                    )) {
                        Text("Choose source").tag(nil as Int?)
                        ForEach(sources) { m in Text(m.label).tag(Optional(m.id)) }
                    }
                    if kind != .audio {
                        Picker("Output port", selection: Binding(
                            get: { source }, set: { source = $0; target = "" }
                        )) {
                            Text("Choose port").tag("")
                            ForEach(sourcePorts, id: \.name) { p in Text("\(p.name) / \(p.kind)").tag(p.name) }
                        }
                    }
                    Picker("To", selection: Binding(
                        get: { to }, set: { to = $0; target = "" }
                    )) {
                        Text("Choose destination").tag(nil as Int?)
                        ForEach(destinations) { m in Text(m.label).tag(Optional(m.id)) }
                    }
                    if kind != .audio {
                        LibraryPicker(label: "Destination port / control", choices: targetPorts.map { p in
                            LibraryChoice(value: p, title: p.replacingOccurrences(of: "_", with: " "),
                                          path: [kind == .modulation ? LibraryIndex.parameter(p) : "Compatible inputs"],
                                          detail: p)
                        }, selection: $target.librarySelection)
                    }
                    if kind == .modulation {
                        HStack {
                            Text("Depth")
                            Slider(value: $depth, in: -1...1)
                            Text(depth, format: .number.precision(.fractionLength(2))).monospacedDigit()
                        }
                    } else {
                        Toggle("Explicit one-sample delay", isOn: $delayed)
                    }
                    Button("CONNECT") {
                        guard let from, let to else { return }
                        if draft.connect(kind: kind, from: from, to: to, source: source,
                                         target: target, depth: depth, delayed: delayed) {
                            message = "Connected"
                        } else { message = "Incompatible, duplicate or instantaneous cyclic connection." }
                    }.disabled(from == nil || to == nil || (kind != .audio && (source.isEmpty || target.isEmpty)))
                    ForEach(draft.routes) { route in
                        HStack {
                            Text(route.label).font(.system(.body, design: .monospaced))
                                .foregroundStyle(route.kind == .audio ? Color.green : Color.orange)
                            Spacer()
                            Button("DISCONNECT") { draft.disconnect(route.id) }
                        }
                    }
                    Divider()
                    Picker("Stereo output", selection: $draft.output) {
                        Text("Choose output").tag(nil as Int?)
                        ForEach(draft.modules.filter { $0.package.audioOut }) { m in
                            Text(m.label).tag(Optional(m.id))
                        }
                    }
                }
            }
            Text(message).font(.caption).foregroundStyle(.secondary)
            HStack {
                Button("CANCEL") { dismiss() }
                Spacer()
                Button("SAVE & OPEN") {
                    guard let ops = draft.operations() else { return }
                    if let error = publish(ops) { message = error }
                    else { dismiss() }
                }.buttonStyle(.borderedProminent).disabled(draft.operations() == nil)
            }
        }
        .padding(22)
        .frame(minWidth: 560, idealWidth: 650, minHeight: 510, idealHeight: 710)
        .background(Color.black)
        .preferredColorScheme(.dark)
    }

    private func clearEndpoints() {
        from = nil
        to = nil
        source = ""
        target = ""
        delayed = false
    }
}
