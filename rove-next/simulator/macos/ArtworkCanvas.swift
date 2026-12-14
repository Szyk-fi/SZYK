import SwiftUI

/// The host fits the square uniformly. Artwork cannot intercept controls.
struct ArtworkCanvas: View {
    let shapes: [ArtShape]
    let values: [String: Double]
    var telemetry = ArtTelemetry()
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Canvas { context, size in
            let side = min(size.width, size.height)
            let scale = side / 1000
            let left = (size.width - side) / 2
            let top = (size.height - side) / 2
            var drawing = context
            drawing.clip(to: Path(CGRect(x: left, y: top, width: side, height: side)))
            for shape in shapes {
                let rgb = shape.rgb
                let color = Color(red: Double((rgb >> 16) & 255) / 255,
                                  green: Double((rgb >> 8) & 255) / 255,
                                  blue: Double(rgb & 255) / 255)
                let x = left + CGFloat(shape.x) * scale
                let y = top + CGFloat(shape.y) * scale
                if shape.kind == .bitmap {
                    let pixels = shape.pixels
                    guard pixels.count == 256 else { continue }
                    let w = CGFloat(shape.a) * scale / 16
                    let h = CGFloat(shape.b) * scale / 16
                    for (index, rgb) in pixels.enumerated() {
                        let pixel = Color(red: Double((rgb >> 16) & 255) / 255,
                                          green: Double((rgb >> 8) & 255) / 255,
                                          blue: Double(rgb & 255) / 255)
                        let rect = CGRect(x: x + CGFloat(index % 16) * w,
                                          y: y + CGFloat(index / 16) * h, width: w, height: h)
                        drawing.fill(Path(rect), with: .color(pixel))
                    }
                } else if shape.kind == .line {
                    var path = Path()
                    path.move(to: CGPoint(x: x, y: y))
                    path.addLine(to: CGPoint(x: left + CGFloat(shape.a) * scale,
                                             y: top + CGFloat(shape.b) * scale))
                    drawing.stroke(path, with: .color(color), lineWidth: 6 * scale)
                } else if shape.kind == .pulse {
                    let factor = CGFloat(shape.pulseScale(milliseconds: reduceMotion ? 0 : telemetry.milliseconds))
                    let w = CGFloat(shape.a) * scale
                    let h = CGFloat(shape.b) * scale
                    let rect = CGRect(x: x + w * (1 - factor) / 2,
                                      y: y + h * (1 - factor) / 2,
                                      width: w * factor, height: h * factor)
                    drawing.fill(Path(ellipseIn: rect), with: .color(color))
                } else {
                    let rect = CGRect(x: x, y: y, width: CGFloat(shape.width(values: values, telemetry: telemetry)) * scale,
                                      height: CGFloat(shape.b) * scale)
                    let path = shape.kind == .ellipse ? Path(ellipseIn: rect) : Path(rect)
                    drawing.fill(path, with: .color(color))
                }
            }
        }
        .background(Color.black)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
