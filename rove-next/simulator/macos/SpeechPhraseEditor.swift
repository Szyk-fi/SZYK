import AppKit
import SwiftUI

struct SpeechPhraseEditor: View {
    @Binding var bankText: String
    @Binding var message: String
    @State private var phrase = SpeechPhrase()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("PHRASE / \(phrase.words.count) OF 16").font(.headline)
                Spacer()
                Button("ADD LPC WORD") { addWord() }.disabled(phrase.words.count >= 16)
                Button("RESET") { reload() }
            }
            if phrase.words.isEmpty {
                Text("Import a caller-owned LPC word to begin, or open a phrase above.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            ForEach(Array(phrase.words.enumerated()), id: \.element.id) { index, word in
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text(String(format: "%02d", index + 1)).monospacedDigit()
                        Text("\(word.bytes.count) bytes").foregroundStyle(.secondary)
                        Spacer()
                        Button("↑") { phrase.move(index, index - 1) }.disabled(index == 0)
                        Button("↓") { phrase.move(index, index + 1) }.disabled(index + 1 == phrase.words.count)
                        Button("−") { phrase.words.remove(at: index) }
                    }
                    if index + 1 < phrase.words.count {
                        Stepper("Gap \(word.gap * 25) ms", value: Binding(
                            get: { phrase.words.indices.contains(index) ? phrase.words[index].gap : 0 },
                            set: { if phrase.words.indices.contains(index) { phrase.words[index].gap = $0 } }
                        ), in: 0...32)
                    }
                }.padding(8).background(Color(white: 0.08))
            }
            Button("APPLY PHRASE") {
                if let asset = phrase.asset {
                    bankText = asset.text
                    message = "Phrase attached. CHECK validates LPC frames; AUDITION plays the phrase."
                }
            }.buttonStyle(.borderedProminent).disabled(phrase.asset == nil)
            Text("Each gap is 25 ms at nominal speed. Total decoded frames including gaps must fit the 256-frame engine limit. CHECK and EXPORT validate the complete phrase; this editor does not generate words from text.")
                .font(.caption).foregroundStyle(.secondary)
        }.onAppear { reload() }
         .onChange(of: bankText) { _ in reload() }
    }

    private func reload() {
        if let asset = AuthorAsset.decode(bankText, engine: "plaits_speech"),
           let loaded = SpeechPhrase(asset) {
            phrase = loaded
        } else { phrase = SpeechPhrase() }
    }

    private func addWord() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.message = "Choose one raw LPC word"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            let properties = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
            guard properties.isRegularFile == true, properties.isSymbolicLink != true,
                  let size = properties.fileSize, (1...2048).contains(size) else {
                throw HostError(message: "Invalid or oversized LPC word")
            }
            let bytes = Array(try Data(contentsOf: url))
            guard bytes.count == size else { throw HostError(message: "Word changed during import") }
            var candidate = phrase
            candidate.words.append(SpeechPhrase.Word(bytes: bytes))
            guard candidate.asset != nil else { throw HostError(message: "Phrase exceeds asset capacity") }
            phrase = candidate
            message = "Word added to draft sequence. Apply to attach."
        } catch { message = error.localizedDescription }
    }
}
