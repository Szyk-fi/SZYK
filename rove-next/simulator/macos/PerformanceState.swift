import Foundation

// Distinct input owners prevent a keyboard release from cancelling a MIDI
// note or latched pad at the same pitch. The simulator merges to one channel.
struct PerformanceState {
    private var pads: [Int: UInt8] = [:]
    private var keyboard: [UInt16: Int] = [:]
    private var midi: [Int: UInt8] = [:]

    static let keyboardOffsets: [UInt16: Int] = [
        0: 0, 13: 1, 1: 2, 14: 3, 2: 4, 3: 5, 17: 6,
        5: 7, 16: 8, 4: 9, 32: 10, 38: 11, 40: 12
    ]

    var notes: [Int: UInt8] {
        var result: [Int: UInt8] = [:]
        for (key, velocity) in pads { result[key] = velocity }
        for key in keyboard.values { result[key] = max(result[key] ?? 0, 100) }
        for (address, velocity) in midi {
            let key = address % 128
            result[key] = max(result[key] ?? 0, velocity)
        }
        return result
    }

    var snapshot: String {
        let values = notes
        return values.isEmpty ? "-" : values.keys.sorted().compactMap { key in
            values[key].map { "\(key):\($0)" }
        }.joined(separator: ",")
    }

    mutating func togglePad(_ key: Int, velocity: UInt8 = 110) {
        guard (0...127).contains(key), (1...127).contains(velocity) else { return }
        if pads[key] != nil { pads.removeValue(forKey: key) } else { pads[key] = velocity }
    }

    /// Replace only the pad owner; keyboard and MIDI notes remain independent.
    @discardableResult
    mutating func setPad(_ key: Int, velocity: UInt8) -> Bool {
        guard (0...127).contains(key), velocity <= 127 else { return false }
        if velocity == 0 { pads.removeValue(forKey: key) }
        else { pads[key] = velocity }
        return true
    }

    mutating func keyDown(_ code: UInt16, base: Int) -> Bool {
        guard let offset = Self.keyboardOffsets[code], (0...127).contains(base),
              base + offset <= 127 else { return false }
        if keyboard[code] == nil { keyboard[code] = base + offset }
        return true
    }

    mutating func keyUp(_ code: UInt16) -> Bool {
        keyboard.removeValue(forKey: code) != nil
    }

    mutating func clearKeyboard() { keyboard.removeAll() }
    mutating func clearMidi() { midi.removeAll() }
    mutating func clearAll() {
        pads.removeAll()
        keyboard.removeAll()
        midi.removeAll()
    }

    // MIDI 1 channel-voice Universal MIDI Packet. CoreMIDI converts the
    // selected input endpoint to MIDI 1.0 UMP for this preview port.
    mutating func accept(_ word: UInt32) {
        guard word >> 28 == 2 else { return }
        let group = Int((word >> 24) & 15)
        let channel = Int((word >> 16) & 15)
        let command = (word >> 20) & 15
        let key = Int((word >> 8) & 255)
        let velocity = UInt8(word & 255)
        guard key < 128, velocity < 128 else { return }
        let owner = group * 16 + channel
        let address = owner * 128 + key
        switch command {
        case 8: midi.removeValue(forKey: address)
        case 9:
            if velocity == 0 { midi.removeValue(forKey: address) }
            else { midi[address] = velocity }
        case 11 where key == 120 || key == 123:
            midi = midi.filter { $0.key / 128 != owner }
        default: break
        }
    }

    // Extract only MIDI 1 channel voice words, not payload words belonging to
    // other UMP messages. Word lengths follow the UMP message type nibble.
    static func channelVoiceWords(_ words: [UInt32]) -> [UInt32] {
        let lengths = [1, 1, 1, 2, 2, 4, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4]
        var result: [UInt32] = []
        var index = 0
        while index < words.count {
            let kind = Int(words[index] >> 28)
            let count = lengths[kind]
            guard index + count <= words.count else { break }
            if kind == 2 { result.append(words[index]) }
            index += count
        }
        return result
    }
}
