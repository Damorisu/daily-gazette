import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var model: AppModel
    @State private var config: AppConfig?
    @State private var keywords = ""
    @State private var categories = ""
    @State private var newName = ""
    @State private var newURL = ""
    @State private var newKind = "news"
    @State private var savedNotice = false

    var body: some View {
        Form {
            if let binding = Binding($config) {
                Section("관심 키워드") {
                    TextField("쉼표로 구분 (예: agent, rag)", text: $keywords)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                Section("arXiv 카테고리") {
                    TextField("쉼표로 구분 (예: cs.CL, cs.LG)", text: $categories)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                Section("소스") {
                    Toggle("Hugging Face 논문", isOn: binding.hfPapers)
                    Toggle("Hugging Face 모델", isOn: binding.hfModels)
                    Toggle("Hugging Face 스페이스", isOn: binding.hfSpaces)
                    Toggle("Hacker News", isOn: binding.hackerNews)
                }
                Section("피드") {
                    ForEach(binding.wrappedValue.feeds) { feed in
                        VStack(alignment: .leading) {
                            Text(feed.name)
                            Text(feed.url).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    .onDelete { binding.wrappedValue.feeds.remove(atOffsets: $0) }
                    TextField("이름", text: $newName)
                    TextField("RSS·Atom 주소", text: $newURL)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Picker("종류", selection: $newKind) {
                        Text("뉴스").tag("news")
                        Text("글").tag("post")
                    }
                    Button("피드 추가") {
                        binding.wrappedValue.feeds.append(FeedSource(name: newName, url: newURL, kind: newKind))
                        newName = ""
                        newURL = ""
                    }
                    .disabled(newName.isEmpty || !newURL.hasPrefix("http"))
                }
                Section {
                    Button("저장") { Task { await save() } }
                    Button("지금 모두 새로 받기") { Task { await model.refresh(force: true) } }
                        .disabled(model.refreshing)
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle("설정")
        .task { await load() }
        .alert("저장했습니다", isPresented: $savedNotice) {
            Button("확인", role: .cancel) {}
        }
    }

    private static func split(_ text: String) -> [String] {
        text.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }

    private func apply(_ loaded: AppConfig) {
        config = loaded
        keywords = loaded.keywords.joined(separator: ", ")
        categories = loaded.arxivCategories.joined(separator: ", ")
    }

    private func load() async {
        if let loaded = await model.config() {
            apply(loaded)
        }
    }

    private func save() async {
        guard var updated = config else { return }
        updated.keywords = Self.split(keywords)
        updated.arxivCategories = Self.split(categories)
        if let saved = await model.save(updated) {
            apply(saved)
            savedNotice = true
        }
    }
}
