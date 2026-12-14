import Foundation

@main
struct SampleBankDraftTests {
    static func main() {
        let asset = SampleAsset.parse(["asset", "tone", "0123456789abcdef", "128", "48000", "16"])!
        var draft = SampleBankDraft()
        precondition(draft.source() == nil)
        draft.zones.append(SampleZone(asset: asset))
        precondition(draft.source()!.contains("zone tone 60 0 127 1 127 0.0 1.0 0.0 2.0 150.0 gate 0 0"))
        draft.zones[0].mode = "loop"
        draft.zones[0].end = 17
        precondition(draft.source() == nil)
        draft.zones[0].end = 16
        precondition(draft.source()!.contains("loop 0 16"))
        draft.zones[0].low = 128
        precondition(draft.source() == nil)
        draft.zones[0].low = 0
        draft.zones[0].gain = .nan
        precondition(draft.source() == nil)
        draft.zones[0].gain = 1
        draft.zones.append(SampleZone(asset: asset))
        precondition(draft.source()!.components(separatedBy: "asset tone ").count == 2)
        let other = SampleAsset(id: "tone", checksum: "1111111111111111", rate: 48000, frames: 16)
        draft.zones.append(SampleZone(asset: other))
        precondition(draft.source() == nil)
        let rows = [["waveform", "48000", "16", "16"]] +
            Array(repeating: ["point", "-0.5", "0.5"], count: 16)
        precondition(SampleWaveform.parse(rows, asset: asset)?.points.count == 16)
        precondition(SampleWaveform.parse(Array(rows.dropLast()), asset: asset) == nil)
    }
}
