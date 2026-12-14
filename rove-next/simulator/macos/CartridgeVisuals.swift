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
