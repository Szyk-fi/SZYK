import SwiftUI

struct RhythmStudio: View {
    let status: SessionRhythm?
    let strips: [SessionStrip]
    let title: (SessionStrip) -> String
    let send: (String) -> Void
    let enabled: Bool

    @State private var destination = UInt64.max
    @State private var lane = 0
    @State private var side = "a"
    @State private var generator = RhythmGenerator()
    @State private var texture = RhythmTexture()
    @State private var mode = 0
    @State private var tempo = 120.0
    @State private var morph = 0.0
    @State private var density = 0.5
    @State private var chaos = 0.2
    @State private var tension = 0.3
    @State private var swing = 0

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("FOUNDRY / RHYTHM").font(.headline.monospaced())
                Spacer()
                Text(status?.running == true ? "RUNNING" : "STOPPED")
                    .foregroundStyle(status?.running == true ? Color.cyan : Color.secondary)
            }
            if let status {
                Picker("Destination", selection: $destination) {
                    Text("Choose percussion instance").tag(UInt64.max)
                    ForEach(strips.filter { status.targets.contains($0.id) }) { strip in
                        Text(title(strip)).tag(strip.id)
                    }
                }
                HStack {
                    Button("BIND STARTER") { send("rhythm-bind \(destination)") }
                        .disabled(status.running || !status.targets.contains(destination))
                    Button(status.running ? "STOP" : "PLAY") {
                        send(status.running ? "rhythm-stop" : "rhythm-start")
                    }.buttonStyle(.borderedProminent).disabled(status.id == nil)
                    Button("UNBIND") { send("rhythm-clear") }.disabled(status.id == nil)
                }
                if status.overflow {
                    Text("Event capacity exceeded. Transport stopped; restart explicitly.")
                        .foregroundStyle(.orange).font(.caption)
                }
                if let config = status.configuration {
                    Text("BEAT \(status.beat, specifier: "%.2f")  /  GENERATED FRAME \(status.frame)")
                        .font(.caption.monospacedDigit())
                    conductor
                    Divider()
                    lanePicker(config, beat: status.beat)
                    editor(running: status.running)
                } else {
                    Text("Launch a Foundry Lane or Spatial Kit, then bind it here.")
                        .foregroundStyle(.secondary)
                }
            } else {
                Text("Waiting for session status").foregroundStyle(.secondary)
            }
        }
        .disabled(!enabled)
        .onAppear { sync() }
        .onChange(of: status?.configuration) { _ in sync() }
        .onChange(of: status?.id) { _ in sync() }
        .onChange(of: lane) { _ in loadLane() }
        .onChange(of: side) { _ in loadLane() }
    }

    private var conductor: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("TEMPO").font(.caption)
                Slider(value: $tempo, in: 20...300, step: 1)
                Text("\(Int(tempo)) BPM").monospacedDigit()
                Button("SET") { send("rhythm-tempo \(tempo)") }
            }
            macro("MORPH A / B", $morph)
            macro("DENSITY", $density)
            macro("CHAOS", $chaos)
            macro("TENSION", $tension)
            Button("APPLY CONDUCTOR") {
                send("rhythm-context \(morph) \(density) \(chaos) \(tension)")
            }
        }
    }

    private func macro(_ name: String, _ value: Binding<Double>) -> some View {
        HStack {
            Text(name).font(.caption).frame(width: 92, alignment: .leading)
            Slider(value: value, in: 0...1)
            Text(value.wrappedValue, format: .number.precision(.fractionLength(2)))
                .font(.caption.monospacedDigit()).frame(width: 48)
        }
    }

    private func lanePicker(_ config: RhythmConfiguration, beat: Double) -> some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 4), spacing: 6) {
            ForEach(0..<8, id: \.self) { i in
                let item = config.lanes[i]
                let length = config.morph < 0.5 ? item.a.steps : item.b.steps
                let position = (beat * 4).truncatingRemainder(dividingBy: Double(length))
                Button {
                    lane = i
                } label: {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("L\(i + 1) / " + ["EUCLID", "CHANCE", "TEXTURE"][item.mode])
                            .font(.caption.monospaced())
                        Text("\(Int(position) + 1)/\(length)   A\(item.a.hits) B\(item.b.hits)")
                            .font(.caption2.monospacedDigit())
                        ProgressView(value: position / Double(length)).tint(.cyan)
                    }.padding(8).frame(maxWidth: .infinity, alignment: .leading)
                        .background(lane == i ? Color.cyan.opacity(0.18) : Color(white: 0.1))
                }.buttonStyle(.plain)
            }
        }
    }

    private func editor(running: Bool) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("LANE \(lane + 1)").font(.headline.monospaced())
                Picker("Side", selection: $side) {
                    Text("A").tag("a")
                    Text("B").tag("b")
                }.pickerStyle(.segmented)
            }
            Picker("Mode", selection: $mode) {
                Text("EUCLID").tag(0)
                Text("CHANCE").tag(1)
                Text("TEXTURE").tag(2)
            }.pickerStyle(.segmented)
            HStack {
                Stepper("STEPS \(generator.steps)", value: $generator.steps, in: 1...32)
                    .onChange(of: generator.steps) { n in
                        generator.hits = min(generator.hits, n)
                        generator.rotation = min(generator.rotation, n - 1)
                    }
                Stepper("HITS \(generator.hits)", value: $generator.hits, in: 0...generator.steps)
                Stepper("ROT \(generator.rotation)", value: $generator.rotation, in: 0...(generator.steps - 1))
            }.font(.caption)
            if mode != 2 {
                macro("CHANCE", $generator.chance)
                macro("ACCENT", $generator.accent)
                macro("RATCHET", $generator.ratchet)
                macro("NUDGE", $generator.nudge)
                macro("HUMAN", $generator.human)
            }
            Button("APPLY GENERATOR") {
                let g = generator
                send("rhythm-lane \(lane) \(side) \(mode) \(g.steps) \(g.hits) \(g.rotation) \(g.chance) \(g.accent) \(g.ratchet) \(g.nudge) \(g.human)")
            }.disabled(!generator.valid)
            if mode == 2 {
                macro("CLOUD RATE", $texture.rate)
                macro("SCATTER", $texture.scatter)
                macro("SWELL", $texture.swell)
                Button("APPLY TEXTURE") {
                    send("rhythm-texture \(lane) \(texture.rate) \(texture.scatter) \(texture.swell)")
                }
            }
            HStack {
                Stepper("SWING \(swing) ticks", value: $swing, in: 0...120)
                Button("SET") { send("rhythm-swing \(swing)") }
            }
            Text("Pattern and texture edits require stopped transport. Playhead shows generated audio, not exact device playback.")
                .font(.caption).foregroundStyle(.secondary)
        }.disabled(running)
    }

    private func sync() {
        guard let status else { return }
        if let id = status.id { destination = id }
        if let config = status.configuration {
            tempo = config.bpm
            morph = config.morph
            density = config.density
            chaos = config.chaos
            tension = config.tension
            swing = config.swing
            loadLane()
        }
    }

    private func loadLane() {
        guard let config = status?.configuration, config.lanes.indices.contains(lane) else { return }
        let item = config.lanes[lane]
        mode = item.mode
        generator = side == "a" ? item.a : item.b
        texture = config.textures[lane]
    }
}
