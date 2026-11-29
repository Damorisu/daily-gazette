import SwiftUI

struct ReadTarget: Identifiable {
    let url: URL
    var id: String { url.absoluteString }
}

enum LaunchOptions {
    static let openFirst = ProcessInfo.processInfo.arguments.contains("-open-first")
    @MainActor static var openedFirst = false
}

struct FeedView: View {
    @EnvironmentObject private var model: AppModel
    let tab: FeedTab
    let tag: String?
    let onTag: (String) -> Void

    @State private var trends: [Trend] = []
    @State private var cards: [Card] = []
    @State private var search = ""
    @State private var reading: ReadTarget?
    @State private var loaded = false

    var body: some View {
        List {
            if let message = model.message {
                Section {
                    Text(message)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
            if tab == .today && tag == nil && search.isEmpty && !trends.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack {
                        ForEach(trends, id: \.term) { trend in
                            Button(trend.term) {
                                search = trend.term
                                Task { await load() }
                            }
                            .buttonStyle(.bordered)
                        }
                    }
                }
            }
            ForEach(cards) { card in
                CardRow(card: card, onTag: onTag)
                    .contentShape(Rectangle())
                    .onTapGesture { open(card, card.url) }
                    .onAppear { Task { await model.record(card, "impression") } }
                    .contextMenu { menu(for: card) }
                    .swipeActions(edge: .leading) {
                        Button {
                            act(card, card.saved ? "unsave" : "save")
                        } label: {
                            Label(card.saved ? "저장 취소" : "저장", systemImage: card.saved ? "bookmark.slash" : "bookmark")
                        }
                        .tint(.blue)
                    }
                    .swipeActions(edge: .trailing) {
                        Button(role: .destructive) {
                            act(card, "hide")
                        } label: {
                            Label("숨기기", systemImage: "eye.slash")
                        }
                    }
            }
            if loaded && cards.isEmpty {
                ContentUnavailableView(
                    "항목이 없습니다",
                    systemImage: "tray",
                    description: Text("아래로 당겨 새로 받습니다.")
                )
            }
        }
        .listStyle(.plain)
        .navigationTitle(tag.map { "#\($0)" } ?? tab.title)
        .searchable(text: $search, prompt: "검색")
        .onSubmit(of: .search) { Task { await load() } }
        .onChange(of: search) { _, value in
            if value.isEmpty { Task { await load() } }
        }
        .refreshable {
            await model.refresh(force: false)
            await load()
        }
        .task(id: model.revision) { await load() }
        .sheet(item: $reading) { target in
            SafariView(url: target.url).ignoresSafeArea()
        }
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                if model.refreshing { ProgressView() }
            }
            ToolbarItem(placement: .topBarTrailing) {
                if tag == nil {
                    NavigationLink {
                        SettingsView()
                    } label: {
                        Image(systemName: "gearshape")
                    }
                }
            }
        }
    }

    private func load() async {
        let query = FeedQuery(
            tab: tag == nil ? tab.rawValue : FeedTab.today.rawValue,
            search: search.isEmpty ? nil : search,
            tag: tag,
            limit: 60
        )
        let page = await model.feed(query)
        cards = page?.items ?? []
        trends = page?.trending ?? []
        loaded = true
        if LaunchOptions.openFirst, !LaunchOptions.openedFirst, tab == .today, tag == nil, let first = cards.first {
            LaunchOptions.openedFirst = true
            open(first, first.url)
        }
    }

    private func open(_ card: Card, _ link: String) {
        guard let url = URL(string: link), let scheme = url.scheme, ["http", "https"].contains(scheme) else { return }
        Task { await model.record(card, "open") }
        reading = ReadTarget(url: url)
    }

    private func act(_ card: Card, _ action: String) {
        Task { await model.record(card, action) }
    }

    @ViewBuilder
    private func menu(for card: Card) -> some View {
        Button {
            act(card, card.saved ? "unsave" : "save")
        } label: {
            Label(card.saved ? "저장 취소" : "저장", systemImage: "bookmark")
        }
        Button {
            act(card, "more")
        } label: {
            Label("이런 것 더", systemImage: "hand.thumbsup")
        }
        Button {
            act(card, "less")
        } label: {
            Label("이런 것 덜", systemImage: "hand.thumbsdown")
        }
        Button(role: .destructive) {
            act(card, "hide")
        } label: {
            Label("숨기기", systemImage: "eye.slash")
        }
        if !card.links.isEmpty {
            Divider()
            ForEach(card.links, id: \.self) { link in
                Button(link.label) { open(card, link.url) }
            }
        }
    }
}
