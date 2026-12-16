import SwiftUI

struct LibraryBrowser<Value: Hashable>: View {
    let choices: [LibraryChoice<Value>]
    var selected: Value? = nil
    let choose: (Value) -> Void
    @State private var path: [String] = []
    @State private var query = ""
    @State private var history = LibraryHistory()
    @State private var tab = "Browse"
    @State private var pending: LibraryChoice<Value>?

    private func confirm(_ choice: LibraryChoice<Value>) {
        guard choices.contains(where: { $0.value == choice.value }) else { return }
        if let key = choice.historyKey { editHistory { $0.record(key) } }
        choose(choice.value)
    }

    private var historyURL: URL? {
        let args = CommandLine.arguments
        return LibraryHistory.location(store: args.count > 2 ? args[2] : "")
    }

    private func editHistory(_ edit: (inout LibraryHistory) -> Void) {
        history = LibraryHistory.change(at: historyURL, fallback: history, edit)
    }

    var body: some View {
        let searching = !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let browsing = tab == "Browse" || searching
        let visible = browsing ? LibraryIndex.visible(choices, path: path, query: query)
            : history.available(choices, recent: tab == "Recent")
        VStack(alignment: .leading, spacing: 8) {
            TextField("Search all categories", text: $query)
                .textFieldStyle(.roundedBorder)
            if choices.contains(where: { $0.historyKey != nil }) {
                Picker("Library", selection: $tab) {
                    Text("Browse").tag("Browse")
                    Text("Favorites").tag("Favorites")
                    Text("Recent").tag("Recent")
                }.pickerStyle(.segmented)
            }
            HStack {
                if browsing && !path.isEmpty {
                    Button { path.removeLast(); query = "" } label: {
                        Label("Back", systemImage: "chevron.left")
                    }
                    Button("All") { path = []; query = "" }
                }
                Text(searching ? "Search results" : (!browsing ? tab : (path.isEmpty ? "Categories" : path.joined(separator: " / "))))
                    .font(.caption).foregroundStyle(.secondary)
                Spacer()
                Text("\(visible.count)").font(.caption.monospacedDigit())
            }
            if browsing && !searching {
                ForEach(LibraryIndex.branches(visible, path: path), id: \.self) { branch in
                    Button { path.append(branch) } label: {
                        HStack {
                            Image(systemName: "folder")
                            Text(branch)
                            Spacer()
                            Text("\(visible.filter { $0.path.starts(with: path + [branch]) }.count)")
                                .foregroundStyle(.secondary)
                            Image(systemName: "chevron.right").font(.caption)
                        }.padding(9).background(Color(white: 0.11))
                    }.buttonStyle(.plain)
                }
            }
            let leaves = searching || !browsing ? visible : visible.filter { $0.path == path }
            ForEach(leaves) { choice in
                HStack(spacing: 6) {
                Button {
                    if choice.preview != nil { pending = choice }
                    else { confirm(choice) }
                } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(choice.title).font(.body)
                            if searching || !choice.detail.isEmpty {
                                Text(([searching ? choice.path.joined(separator: " / ") : "", choice.detail]
                                    .filter { !$0.isEmpty }).joined(separator: " · "))
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                        }
                        Spacer()
                        if selected == choice.value {
                            Image(systemName: "checkmark").foregroundStyle(.cyan)
                        }
                    }.padding(9).background(Color(white: 0.08))
                }.buttonStyle(.plain)
                if let key = choice.historyKey {
                    Button { editHistory { $0.toggle(key) } } label: {
                        Image(systemName: history.favorites.contains(key) ? "star.fill" : "star")
                            .foregroundStyle(history.favorites.contains(key) ? Color.yellow : Color.secondary)
                    }.buttonStyle(.plain)
                        .accessibilityLabel(history.favorites.contains(key) ? "Remove favorite" : "Add favorite")
                }
                }
            }
            if visible.isEmpty {
                Text("No matching options.").font(.caption).foregroundStyle(.secondary)
            }
        }
        .sheet(item: $pending) { choice in
            if let preview = choice.preview {
                VStack(alignment: .leading, spacing: 16) {
                    HStack(alignment: .top, spacing: 16) {
                        Image(systemName: preview.symbol)
                            .font(.system(size: 42, weight: .light))
                            .foregroundStyle(.cyan)
                            .frame(width: 92, height: 92)
                            .background(Color(white: 0.12))
                        VStack(alignment: .leading, spacing: 8) {
                            Text(choice.title).font(.title2.bold())
                            Text(choice.path.joined(separator: " / "))
                                .font(.caption).foregroundStyle(.secondary)
                            Text(preview.summary).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Divider()
                    ForEach(preview.facts, id: \.self) { fact in
                        Text(fact).font(.caption.monospaced()).foregroundStyle(.secondary)
                    }
                    HStack {
                        Button("Back") { pending = nil }.keyboardShortcut(.cancelAction)
                        Spacer()
                        Button(preview.action) {
                            pending = nil
                            confirm(choice)
                        }.buttonStyle(.borderedProminent)
                            .keyboardShortcut(.defaultAction)
                            .disabled(!choices.contains(where: { $0.value == choice.value }))
                    }
                }.padding(24).frame(width: 440)
                    .preferredColorScheme(.dark)
            }
        }
        .onAppear { history = LibraryHistory.load(at: historyURL) }
        .onChange(of: choices.map(\.value)) { _ in
            while !path.isEmpty && !choices.contains(where: { $0.path.starts(with: path) }) {
                path.removeLast()
            }
        }
    }
}

struct LibraryPicker<Value: Hashable>: View {
    let label: String
    let choices: [LibraryChoice<Value>]
    @Binding var selection: Value?
    var allowsClear = true
    @State private var open = false

    var body: some View {
        HStack {
            Text(label)
            Spacer()
            Button {
                open = true
            } label: {
                HStack {
                    Text(choices.first(where: { $0.value == selection })?.title ?? "Choose…")
                        .lineLimit(1)
                    Image(systemName: "chevron.up.chevron.down").font(.caption)
                }
            }.disabled(choices.isEmpty)
            .popover(isPresented: $open) {
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text(label).font(.headline)
                        Spacer()
                        if allowsClear {
                            Button("Clear") { selection = nil; open = false }
                        }
                        Button("Cancel") { open = false }
                    }
                    ScrollView {
                        LibraryBrowser(choices: choices, selected: selection) { value in
                            guard choices.contains(where: { $0.value == value }) else { return }
                            selection = value
                            open = false
                        }
                    }
                }.padding(14).frame(width: 400, height: 440)
            }
        }
    }
}

extension Binding where Value == String {
    var librarySelection: Binding<String?> {
        Binding<String?>(get: { wrappedValue.isEmpty ? nil : wrappedValue },
                         set: { wrappedValue = $0 ?? "" })
    }
}
