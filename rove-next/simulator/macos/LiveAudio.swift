import AVFoundation
import Foundation

// Dedicated serial IPC worker. Neither pipe I/O nor Rust control preparation
// runs in an audio render callback. One request at a time, fixed packet size.
final class StreamPipe {
    static let frames = 1024
    static let pcmBytes = 4 + frames * 12
    static let bins = frames / 2 + 1
    static let bytes = pcmBytes + bins * 4
    private let process = Process()
    private let input = Pipe()
    private let output = Pipe()
    private let worker = DispatchQueue(label: "rove.preview.stream", qos: .userInitiated)

    init(runtime: String, store: String, tile: Tile) throws {
        process.executableURL = URL(fileURLWithPath: runtime)
        process.environment = runtimeEnvironment(store: store)
        switch tile.engine {
        case "super": process.arguments = ["super", "stream", store]
        case "super_plaits": process.arguments = ["super", "plaits-stream", store, tile.id]
        case "rack": process.arguments = ["preview", "rack-stream", store]
        case "arrangement": process.arguments = ["arrangement", "stream", store, tile.id]
        default: process.arguments = ["preview", "stream", store, tile.id, tile.release]
        }
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.standardError
        try process.run()
    }

    func request(_ command: String, completion: @escaping (Result<Data, Error>) -> Void) {
        worker.async { [self] in
            let result = Result {
                try input.fileHandleForWriting.write(contentsOf: Data((command + "\n").utf8))
                var packet = Data()
                while packet.count < Self.bytes {
                    guard let next = try output.fileHandleForReading.read(upToCount: Self.bytes - packet.count),
                          !next.isEmpty else {
                        throw HostError(message: "Cartridge stream ended")
                    }
                    packet.append(next)
                }
                guard packet.prefix(4) == Data("ROV2".utf8) else {
                    throw HostError(message: "Invalid stream packet")
                }
                return packet
            }
            DispatchQueue.main.async { completion(result) }
        }
    }

    // Stop can interrupt a pending read. Endpoint cleanup follows on the
    // serial worker; no waitUntilExit on the UI or audio thread.
    func stop() {
        if process.isRunning { process.terminate() }
        worker.async { [self] in
            try? input.fileHandleForWriting.close()
            try? output.fileHandleForReading.close()
            process.waitUntilExit()
        }
    }
}

@MainActor
final class LiveAudio {
    private let pipe: StreamPipe
    private let engine = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    private let format: AVAudioFormat
    private let command: () -> String
    private let report: ([Point], Double, Double, [Double]) -> Void
    private let failure: (String) -> Void
    private let cv: Bool
    private var timer: Timer?
    private var outstanding = false
    private var queued = 0
    private var started = false
    private var stopped = false

    init(runtime: String, store: String, tile: Tile, cv: Bool,
         command: @escaping () -> String,
         report: @escaping ([Point], Double, Double, [Double]) -> Void,
         failure: @escaping (String) -> Void) throws {
        guard let format = AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 2) else {
            throw HostError(message: "Cannot construct preview audio format")
        }
        self.format = format
        self.cv = cv
        self.command = command
        self.report = report
        self.failure = failure
        pipe = try StreamPipe(runtime: runtime, store: store, tile: tile)
        engine.attach(player)
        engine.connect(player, to: engine.mainMixerNode, format: format)
        do {
            try engine.start()
        } catch {
            pipe.stop()
            throw error
        }
        timer = Timer.scheduledTimer(withTimeInterval: 0.008, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.pump() }
        }
        pump()
    }

    private func pump() {
        guard !stopped, !outstanding, queued < 3 else { return }
        outstanding = true
        pipe.request(command()) { [weak self] result in
            guard let self, !self.stopped else { return }
            self.outstanding = false
            do {
                try self.schedule(result.get())
                self.pump()
            } catch {
                self.stop()
                self.failure(error.localizedDescription)
            }
        }
    }

    private func schedule(_ data: Data) throws {
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(StreamPipe.frames)),
              let channels = buffer.floatChannelData else {
            throw HostError(message: "Cannot allocate preview buffer")
        }
        buffer.frameLength = AVAudioFrameCount(StreamPipe.frames)
        var points: [Point] = []
        points.reserveCapacity(128)
        var peak = 0.0
        var energy = 0.0
        var low = Double.infinity
        var high = -Double.infinity
        var valid = true
        var spectrum: [Double] = []
        spectrum.reserveCapacity(StreamPipe.bins)
        data.withUnsafeBytes { bytes in
            for i in 0..<StreamPipe.frames {
                let offset = 4 + i * 12
                func sample(_ channel: Int) -> Float {
                    Float(bitPattern: UInt32(littleEndian: bytes.loadUnaligned(fromByteOffset: offset + channel * 4, as: UInt32.self)))
                }
                let l = sample(0)
                let r = sample(1)
                let signal = sample(2)
                if !l.isFinite || !r.isFinite || !signal.isFinite {
                    valid = false
                    break
                }
                channels[0][i] = l
                channels[1][i] = r
                peak = max(peak, Double(max(abs(l), abs(r))))
                energy += Double(l) * Double(l) + Double(r) * Double(r)
                let value = Double(cv ? signal : l)
                low = min(low, value)
                high = max(high, value)
                if i % 8 == 7 {
                    points.append(Point(low: low, high: high))
                    low = Double.infinity
                    high = -Double.infinity
                }
            }
            if valid {
                for i in 0..<StreamPipe.bins {
                    let offset = StreamPipe.pcmBytes + i * 4
                    let amplitude = Float(bitPattern: UInt32(littleEndian: bytes.loadUnaligned(fromByteOffset: offset, as: UInt32.self)))
                    guard amplitude.isFinite, amplitude >= 0 else {
                        valid = false
                        break
                    }
                    spectrum.append(Double(amplitude))
                }
            }
        }
        guard valid else { throw HostError(message: "Invalid audio or analysis sample") }
        queued += 1
        player.scheduleBuffer(buffer, completionCallbackType: .dataPlayedBack) { [weak self] _ in
            Task { @MainActor in
                guard let self, !self.stopped else { return }
                self.queued = max(0, self.queued - 1)
                self.pump()
            }
        }
        if !started && queued >= 2 {
            player.play()
            started = true
        }
        report(points, peak, sqrt(energy / Double(StreamPipe.frames * 2)), spectrum)
    }

    func stop() {
        guard !stopped else { return }
        stopped = true
        timer?.invalidate()
        timer = nil
        player.stop()
        engine.stop()
        pipe.stop()
    }
}
