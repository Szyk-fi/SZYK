import SwiftUI

enum CartridgePalette {
    static func accent(_ theme: String?) -> Color {
        switch theme {
        case "amber": return Color(red: 1.0, green: 0.72, blue: 0.28)
        case "ice": return Color(red: 0.48, green: 0.80, blue: 1.0)
        case "magenta": return Color(red: 1.0, green: 0.53, blue: 0.82)
        case "mono": return Color(white: 0.92)
        default: return Color(red: 0.60, green: 0.94, blue: 0.76)
        }
    }
}

/// Host-owned control. Vertical drag avoids angular wraparound at the ends;
/// accessible increments and explicit buttons provide non-drag alternatives.
struct CartridgeKnob: View {
    @Binding var value: Double
    let label: String
    let accent: Color
    @State private var start: Double?

    var body: some View {
        HStack(spacing: 14) {
            Button("−") { adjust(-0.02) }
                .accessibilityLabel("Decrease " + label)
            ZStack {
                Circle().fill(Color(white: 0.10))
                Circle().trim(from: 0, to: 0.75)
                    .stroke(Color(white: 0.25), style: StrokeStyle(lineWidth: 5, lineCap: .round))
                    .rotationEffect(.degrees(135)).padding(4)
                Circle().trim(from: 0, to: CGFloat(0.75 * min(1, max(0, value))))
                    .stroke(accent, style: StrokeStyle(lineWidth: 5, lineCap: .round))
                    .rotationEffect(.degrees(135)).padding(4)
                Capsule().fill(accent).frame(width: 3, height: 15)
                    .offset(y: -15).rotationEffect(.degrees(-135 + 270 * value))
            }
            .frame(width: 70, height: 70)
            .contentShape(Circle())
            .gesture(DragGesture(minimumDistance: 1)
                .onChanged { gesture in
                    if start == nil { start = value }
                    value = min(1, max(0, (start ?? value) - Double(gesture.translation.height) / 160))
                }
                .onEnded { _ in start = nil })
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
            .accessibilityValue(Text(value.formatted(.percent.precision(.fractionLength(0)))))
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: adjust(0.02)
                case .decrement: adjust(-0.02)
                @unknown default: break
                }
            }
            Button("+") { adjust(0.02) }
                .accessibilityLabel("Increase " + label)
        }
        .buttonStyle(.bordered)
        .tint(accent)
    }

    private func adjust(_ delta: Double) {
        value = min(1, max(0, value + delta))
    }
}


/// Compact routing matrix; rows are destinations, columns are modulators.
/// The data comes from the same scalar bus table used by the audio engine.
struct FmRoutingPanel: View {
    let routing: FmRouting
    let accent: Color
    let selectAlgorithm: (Int) -> Void
    let selectOperator: (Int) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(String(format: "ALGORITHM %02d / 32", routing.algorithm + 1))
                    .font(.system(.headline, design: .monospaced))
                Spacer()
                Button("−") { selectAlgorithm(routing.algorithm - 1) }
                    .disabled(routing.algorithm == 0)
                Button("+") { selectAlgorithm(routing.algorithm + 1) }
                    .disabled(routing.algorithm == 31)
                Button("INHERIT") { selectAlgorithm(-1) }
                    .disabled(routing.inherited)
            }
            Text("MODULATOR → OPERATOR   •   FB \(routing.feedback)")
                .font(.system(.caption2, design: .monospaced)).foregroundStyle(accent)
            HStack(spacing: 4) {
                Text("TO").frame(width: 50)
                ForEach(0..<6, id: \.self) { source in
                    Text("\(6 - source)").frame(maxWidth: .infinity)
                }
                Text("OUT").frame(width: 38)
            }.font(.system(.caption2, design: .monospaced)).foregroundStyle(.secondary)
            ForEach(0..<6, id: \.self) { destination in
                HStack(spacing: 4) {
                    Button("OP \(6 - destination)") { selectOperator(destination) }
                        .buttonStyle(.plain)
                        .font(.system(.caption, design: .monospaced))
                        .frame(width: 50, height: 28)
                        .background(Color(white: 0.12))
                    ForEach(0..<6, id: \.self) { source in
                        let connected = routing.connects(from: source, to: destination)
                        let loop = source == destination && routing.loops(destination)
                        Text(loop ? "↻" : connected ? "●" : "·")
                            .foregroundStyle(connected || loop ? accent : Color.secondary)
                            .frame(maxWidth: .infinity, minHeight: 28)
                            .background(connected || loop ? accent.opacity(0.13) : Color(white: 0.08))
                            .accessibilityLabel("Operator \(6 - source) to \(6 - destination): " +
                                                (loop ? "self feedback" : connected ? "modulation" : "none"))
                    }
                    Text(routing.carrier(destination) ? "●" : "·")
                        .foregroundStyle(routing.carrier(destination) ? accent : Color.secondary)
                        .frame(width: 38, height: 28)
                        .accessibilityLabel(routing.carrier(destination) ? "Audio carrier" : "Modulator only")
                }
            }
            Text("Potential routing for new notes. Tap an operator to edit.")
                .font(.caption2).foregroundStyle(.secondary)
            if routing.algorithm == 3 || routing.algorithm == 5 {
                Text("Original split feedback is not implemented by the scalar engine.")
                    .font(.caption2).foregroundStyle(.secondary)
            }
        }
        .padding(12)
        .background(Color.black)
        .tint(accent)
    }
}


/// Raw stage-target sketch: horizontal spacing is not envelope time.
struct FmEnvelopePanel: View {
    let envelope: FmEnvelope
    let accent: Color
    let editable: (Int) -> Bool
    let change: (Int, Int) -> Void
    @State private var dragStage: Int?
    @State private var dragValue: Int?

    private func level(_ stage: Int) -> Int {
        dragStage == stage ? dragValue ?? envelope.levels[stage] : envelope.levels[stage]
    }

    private func point(_ stage: Int, in size: CGSize) -> CGPoint {
        CGPoint(x: 12 + CGFloat(stage + 1) * max(1, size.width - 24) / 4,
                y: 12 + (1 - CGFloat(level(stage)) / 99) * max(1, size.height - 24))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(envelope.title).font(.system(.headline, design: .monospaced))
            GeometryReader { geo in
                let size = geo.size
                ZStack {
                    Path { path in
                        for fraction in [0.0, 0.5, 1.0] {
                            let y = 12 + CGFloat(fraction) * max(1, size.height - 24)
                            path.move(to: CGPoint(x: 12, y: y))
                            path.addLine(to: CGPoint(x: size.width - 12, y: y))
                        }
                    }.stroke(Color(white: 0.25), style: StrokeStyle(lineWidth: 1, dash: [3, 5]))
                    Path { path in
                        let start = envelope.operatorNumber == 0 ? envelope.levels[3] : 0
                        path.move(to: CGPoint(x: 12, y: 12 + (1 - CGFloat(start) / 99) * max(1, size.height - 24)))
                        for stage in 0..<4 { path.addLine(to: point(stage, in: size)) }
                    }.stroke(accent, lineWidth: 2)
                    ForEach(0..<4, id: \.self) { stage in
                        Circle().fill(envelope.inherits(stage + 4) ? Color(white: 0.55) : accent)
                            .frame(width: 14, height: 14)
                            .padding(9)
                            .contentShape(Rectangle())
                            .position(point(stage, in: size))
                            .gesture(DragGesture(minimumDistance: 1)
                                .onChanged { gesture in
                                    guard editable(stage + 4) else { return }
                                    dragStage = stage
                                    let raw = Double(envelope.levels[stage]) -
                                        Double(gesture.translation.height / max(1, size.height - 24)) * 99
                                    dragValue = Int(min(99, max(0, raw)).rounded())
                                }
                                .onEnded { _ in
                                    if dragStage == stage, let value = dragValue, editable(stage + 4) {
                                        change(stage + 4, value)
                                    }
                                    dragStage = nil
                                    dragValue = nil
                                })
                            .accessibilityLabel("Stage \(stage + 1) level \(level(stage))")
                    }
                }
            }.frame(height: 124)
            HStack {
                ForEach(0..<4, id: \.self) { stage in
                    VStack(spacing: 5) {
                        Text(["1", "2", "3 HOLD", "4 RELEASE"][stage])
                            .font(.system(.caption2, design: .monospaced))
                        parameter(stage, label: "R")
                        parameter(stage + 4, label: "L")
                    }.frame(maxWidth: .infinity)
                }
            }
            Text("Raw rate/level targets • stage spacing is not time • edits affect new notes")
                .font(.caption2).foregroundStyle(.secondary)
        }.padding(12).background(Color.black).tint(accent)
    }

    private func parameter(_ slot: Int, label: String) -> some View {
        let value = envelope.raw(slot)
        return VStack(spacing: 3) {
            Text("\(label) \(value)" + (envelope.inherits(slot) ? "*" : ""))
                .font(.system(.caption, design: .monospaced)).foregroundStyle(accent)
            HStack(spacing: 2) {
                Button("−") { change(slot, max(0, value - 1)) }.disabled(value == 0)
                Button("+") { change(slot, min(99, value + 1)) }.disabled(value == 99)
            }
            Button("INH") { change(slot, -1) }.disabled(envelope.inherits(slot))
                .accessibilityLabel("Inherit " + envelope.key(slot))
        }.disabled(!editable(slot))
    }
}
