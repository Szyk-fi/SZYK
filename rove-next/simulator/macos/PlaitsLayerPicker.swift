import SwiftUI

struct PlaitsLayerPicker: View {
    let slots: [RackModule]
    let launch: ([String]) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var count = 3
    @State private var choices = ["8", "9", "13"]

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("SUPER SYNTH / LAYERS").font(.system(.headline, design: .monospaced))
            Text("Choose up to three independent synthesis engines. Duplicate engines have independent state. Each layer has its own controls and note subscription.")
                .font(.caption).foregroundStyle(.secondary)
            Stepper("Layers: \(count)", value: $count, in: 1...3)
            ForEach(0..<count, id: \.self) { i in
                LibraryPicker(label: "Layer \(i + 1)", choices: slots.map { slot in
                    LibraryChoice(value: slot.id, title: slot.title,
                                  path: Array(LibraryIndex.engine(slot.engine ?? "").dropFirst()),
                                  detail: "Slot " + slot.id,
                                  historyKey: slot.engine.map { "plaits:" + $0 })
                }, selection: $choices[i].librarySelection, allowsClear: false)
            }
            Text("LAYERS → TEXTURE → MORPH → SPECTRAL → MASTER")
                .font(.system(size: 11, design: .monospaced))
            Text("Layer 1 is enabled initially. Enable additional layers on their control pages. Changing the engine selection creates a fresh session.")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Button("CANCEL") { dismiss() }
                Spacer()
                Button("OPEN WORKSPACE") { launch(Array(choices.prefix(count))) }
                    .buttonStyle(.borderedProminent)
                    .disabled(slots.count != 24)
            }
        }.padding(24).frame(width: 440).preferredColorScheme(.dark)
    }
}
