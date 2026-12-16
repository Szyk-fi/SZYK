import SwiftUI

struct LibraryBrowser<Value: Hashable>: View {
    let choices: [LibraryChoice<Value>]
    var selected: Value? = nil
    let choose: (Value) -> Void
    @State private var path: [String] = []
    @State private var query = ""

    var body: some View {
        let searching = !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let visible = LibraryIndex.visible(choices, path: path, query: query)
        VStack(alignment: .leading, spacing: 8) {
            TextField("Search all categories", text: $query)
                .textFieldStyle(.roundedBorder)
            HStack {
                if !path.isEmpty {
                    Button { path.removeLast(); query = "" } label: {
                        Label("Back", systemImage: "chevron.left")
                    }
                    Button("All") { path = []; query = "" }
                }
                Text(searching ? "Search results" : (path.isEmpty ? "Categories" : path.joined(separator: " / ")))
                    .font(.caption).foregroundStyle(.secondary)
                Spacer()
                Text("\(visible.count)").font(.caption.monospacedDigit())
            }
            if !searching {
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
            let leaves = searching ? visible : visible.filter { $0.path == path }
            ForEach(leaves) { choice in
                Button { choose(choice.value) } label: {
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
            }
            if visible.isEmpty {
                Text("No matching options.").font(.caption).foregroundStyle(.secondary)
            }
        }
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
