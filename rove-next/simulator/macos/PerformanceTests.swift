import Foundation

@main
struct PerformanceTests {
    static func word(_ command: UInt32, _ channel: UInt32, _ key: UInt32, _ velocity: UInt32, group: UInt32 = 0) -> UInt32 {
        0x20000000 | group << 24 | command << 20 | channel << 16 | key << 8 | velocity
    }

    static func main() {
        var state = PerformanceState()
        precondition(state.keyDown(0, base: 60))
        state.togglePad(60)
        state.accept(word(9, 0, 60, 127))
        precondition(state.snapshot == "60:127")
        state.accept(word(9, 0, 60, 0))
        precondition(state.snapshot == "60:110")
        state.togglePad(60)
        precondition(state.snapshot == "60:100")
        precondition(state.keyDown(0, base: 72))
        precondition(state.keyUp(0))
        precondition(state.snapshot == "-")
        state.accept(word(9, 0, 61, 40))
        state.accept(word(9, 1, 61, 80))
        state.accept(word(9, 1, 61, 100, group: 1))
        state.accept(word(11, 1, 123, 0))
        precondition(state.snapshot == "61:100")
        state.accept(word(8, 1, 61, 0, group: 1))
        precondition(state.snapshot == "61:40")
        state.togglePad(62)
        state.clearMidi()
        precondition(state.snapshot == "62:110")
        state.clearAll()
        precondition(state.snapshot == "-")
        let valid = word(9, 0, 60, 99)
        precondition(PerformanceState.channelVoiceWords([0x40000000, valid, valid]) == [valid])
        precondition(PerformanceState.channelVoiceWords([0x50000000, valid]).isEmpty)
        precondition(!state.keyDown(99, base: 60))
        precondition(!state.keyDown(40, base: 120))
        print("Performance input ownership and UMP tests passed")
    }
}
