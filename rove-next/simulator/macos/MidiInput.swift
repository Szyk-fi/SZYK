import CoreMIDI
import Foundation

struct MidiSource: Identifiable, Hashable {
    let id: MIDIEndpointRef
    let name: String
}

@MainActor
final class MidiInput {
    private var client: MIDIClientRef = 0
    private var port: MIDIPortRef = 0
    private var endpoint: MIDIEndpointRef = 0
    private var generation: UInt64 = 0
    private let receive: ([UInt32]) -> Void
    private let disconnected: () -> Void

    init(receive: @escaping ([UInt32]) -> Void, disconnected: @escaping () -> Void) throws {
        self.receive = receive
        self.disconnected = disconnected
        let status = MIDIClientCreateWithBlock("ROVE Cartridge Lab" as CFString, &client) { _ in }
        guard status == noErr else { throw HostError(message: "MIDI client: \(status)") }
    }

    func sources() -> [MidiSource] {
        (0..<MIDIGetNumberOfSources()).compactMap { index in
            let source = MIDIGetSource(index)
            guard source != 0 else { return nil }
            var value: Unmanaged<CFString>?
            let status = MIDIObjectGetStringProperty(source, kMIDIPropertyDisplayName, &value)
            let name = status == noErr ? value.map { $0.takeRetainedValue() as String } : nil
            return MidiSource(id: source, name: name ?? "MIDI input \(index + 1)")
        }
    }

    func checkConnection(_ sources: [MidiSource]) {
        if endpoint != 0 && !sources.contains(where: { $0.id == endpoint }) {
            disconnect()
        }
    }

    func connect(_ source: MIDIEndpointRef) throws {
        disconnect()
        guard source != 0 else { return }
        guard sources().contains(where: { $0.id == source }) else {
            throw HostError(message: "MIDI source is no longer available")
        }
        let token = generation
        let status = MIDIInputPortCreateWithProtocol(
            client, "Preview notes" as CFString, ._1_0, &port
        ) { [weak self] list, _ in
            // CoreMIDI owns the variable-length event list only for this call.
            // Copy complete channel voice words, then cross to the main actor.
            let words = Self.copyWords(list)
            guard !words.isEmpty else { return }
            DispatchQueue.main.async { [weak self] in
                guard let self, self.generation == token, self.endpoint != 0 else { return }
                self.receive(words)
            }
        }
        guard status == noErr else {
            port = 0
            throw HostError(message: "MIDI port: \(status)")
        }
        let result = MIDIPortConnectSource(port, source, nil)
        guard result == noErr else {
            MIDIPortDispose(port)
            port = 0
            throw HostError(message: "MIDI connection: \(result)")
        }
        endpoint = source
    }

    private nonisolated static func copyWords(_ list: UnsafePointer<MIDIEventList>) -> [UInt32] {
        guard let offset = MemoryLayout<MIDIEventList>.offset(of: \.packet),
              let wordsOffset = MemoryLayout<MIDIEventPacket>.offset(of: \.words) else { return [] }
        var packet = UnsafeRawPointer(list).advanced(by: offset).assumingMemoryBound(to: MIDIEventPacket.self)
        var result: [UInt32] = []
        // CoreMIDI provides valid packets. Bound work per callback; overflow
        // clears the MIDI owners instead of dropping a possible note-off.
        guard list.pointee.numPackets <= 128 else { return [UInt32.max] }
        for _ in 0..<list.pointee.numPackets {
            let count = Int(packet.pointee.wordCount)
            guard count <= 64, result.count + count <= 2048 else { return [UInt32.max] }
            let words = UnsafeRawPointer(packet).advanced(by: wordsOffset).assumingMemoryBound(to: UInt32.self)
            result += PerformanceState.channelVoiceWords(Array(UnsafeBufferPointer(start: words, count: count)))
            packet = UnsafePointer(MIDIEventPacketNext(packet))
        }
        return result
    }

    func disconnect() {
        generation &+= 1
        if port != 0 {
            if endpoint != 0 { MIDIPortDisconnectSource(port, endpoint) }
            MIDIPortDispose(port)
        }
        port = 0
        endpoint = 0
        disconnected()
    }

    func close() {
        disconnect()
        if client != 0 { MIDIClientDispose(client) }
        client = 0
    }
}
