import SwiftUI

struct SpectrumView: View {
    let amplitudes: [Double]

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("SPECTRUM / L · HANN · 1024 FFT")
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .foregroundStyle(.secondary)
            Canvas { context, size in
                let plotWidth = max(1, size.width - 42)
                let plotHeight = max(1, size.height - 22)
                let minHz = 48000.0 / 1024
                let maxHz = 24000.0
                func x(_ hz: Double) -> CGFloat {
                    40 + plotWidth * CGFloat(log(hz / minHz) / log(maxHz / minHz))
                }
                func y(_ db: Double) -> CGFloat {
                    plotHeight * CGFloat(-max(-90, min(0, db)) / 90)
                }
                var grid = Path()
                for db in [0, -30, -60, -90] {
                    let row = y(Double(db))
                    grid.move(to: CGPoint(x: 40, y: row))
                    grid.addLine(to: CGPoint(x: size.width, y: row))
                    context.draw(Text("\(db)").font(.system(size: 9, design: .monospaced)).foregroundColor(.secondary),
                                 at: CGPoint(x: 19, y: row))
                }
                for hz in [100.0, 1000, 10000] {
                    let column = x(hz)
                    grid.move(to: CGPoint(x: column, y: 0))
                    grid.addLine(to: CGPoint(x: column, y: plotHeight))
                    let label = hz >= 1000 ? "\(Int(hz / 1000))k" : "\(Int(hz))"
                    context.draw(Text(label).font(.system(size: 9, design: .monospaced)).foregroundColor(.secondary),
                                 at: CGPoint(x: column, y: plotHeight + 10))
                }
                context.stroke(grid, with: .color(.white.opacity(0.13)), lineWidth: 1)
                guard amplitudes.count == 513 else { return }
                var trace = Path()
                for bin in 1..<amplitudes.count {
                    let hz = Double(bin) * minHz
                    let db = 20 * log10(max(1e-12, amplitudes[bin]))
                    let point = CGPoint(x: x(hz), y: y(db))
                    if bin == 1 { trace.move(to: point) } else { trace.addLine(to: point) }
                }
                context.stroke(trace, with: .color(Color(red: 0.60, green: 0.94, blue: 0.76)), lineWidth: 1.5)
            }.frame(minHeight: 140)
            Text("dBFS amplitude · 46.9 Hz bin spacing · generated audio")
                .font(.system(size: 10, design: .monospaced)).foregroundStyle(.secondary)
        }.background(Color.black)
    }
}
