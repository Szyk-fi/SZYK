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
