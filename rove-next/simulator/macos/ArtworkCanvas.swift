import SwiftUI

/// The host fits the square uniformly. Artwork cannot intercept controls.
struct ArtworkCanvas: View {
    let shapes: [ArtShape]
    let values: [String: Double]
    var telemetry = ArtTelemetry()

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
                if shape.kind == .line {
                    var path = Path()
                    path.move(to: CGPoint(x: x, y: y))
                    path.addLine(to: CGPoint(x: left + CGFloat(shape.a) * scale,
                                             y: top + CGFloat(shape.b) * scale))
                    drawing.stroke(path, with: .color(color), lineWidth: 6 * scale)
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
