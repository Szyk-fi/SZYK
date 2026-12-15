import Foundation

@main
struct FmProtocolTests {
    static func main() {
        var ranges = 0
        for low in -1..<99 {
            for high in (low + 1)...99 {
                let range = IntegerControlRange(low: low, high: high)!
                precondition(range.adjust(0, by: -1) == 0)
                precondition(range.adjust(1, by: 1) == 1)
                precondition(range.adjust(0, by: Int.max) == 1)
                precondition(range.adjust(1, by: Int.min) == 0)
                for raw in low...high {
                    let normalized = Double(raw - low) / Double(high - low)
                    let wire = Double(Float(normalized))
                    precondition(range.raw(wire) == raw)
                    precondition(range.raw(range.adjust(wire, by: 1)) == min(high, raw + 1))
                    precondition(range.raw(range.adjust(wire, by: -1)) == max(low, raw - 1))
                }
                ranges += 1
            }
        }
        let header = "ok view-detail 2 0 1 0 1920 1080"
        let route = "@fm=0:5:0:40:1:0:1:2:4:0:16"
        let envelope = "@eg=6:255:99:65:42:55:99:76:57:0"
        let fields = (1...4).map { "op6_rate\($0)=0:-1:99" }
            + (1...4).map { "op6_level\($0)=0:-1:99" }
        let line = ([header, route, envelope] + fields).joined(separator: " ")
        guard let view = SessionViewState.parse(line),
              let fm = view.fm, let eg = view.envelope else {
            preconditionFailure("valid full FM view rejected")
        }
        precondition(view.controls.count == 8 && view.integerRanges.count == 8)
        precondition(fm.connects(from: 0, to: 1) && fm.carrier(5) && fm.loops(0))
        precondition(eg.key(7) == "op6_level4" && eg.inherits(7) && eg.raw(7) == 0)
        precondition(view.integerRanges["op6_rate1"]?.display(0) == "INHERIT")
        precondition(SessionViewState.parse("ok view 1 0 0 0 1920 1080 gain=0.8") != nil)
        for invalid in [
            line + " extra=0", line + " " + route,
            line.replacingOccurrences(of: route, with: ""),
            line.replacingOccurrences(of: route, with: "@fm=32:5:0:40:1:0:1:2:4:0:16"),
            line.replacingOccurrences(of: envelope, with: "@eg=6:256:99:65:42:55:99:76:57:0"),
            line.replacingOccurrences(of: "op6_rate1=0:-1:99", with: "op6_rate1=nan:-1:99"),
            line.replacingOccurrences(of: "op6_rate1=0:-1:99", with: "op6_rate1=0:-2:99"),
            "ok view 1 0 0 0 1920 1080 " + route
        ] {
            precondition(SessionViewState.parse(invalid) == nil, invalid)
        }
        precondition(FmLoadReply.parse("ok fm-loaded 7", instance: 7) == .loaded)
        precondition(FmLoadReply.parse("error stale focused view", instance: 7) == .rejected("stale focused view"))
        for invalid in ["ok fm-loaded 8", "ok fm-loaded 7 extra", "ok ok", "error ", ""] {
            precondition(FmLoadReply.parse(invalid, instance: 7) == .uncertain)
        }
        print("FM protocol, load acknowledgements and exact integer stepping verified across \(ranges) ranges")
    }
}
