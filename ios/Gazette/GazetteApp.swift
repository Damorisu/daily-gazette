import SwiftUI

@main
struct GazetteApp: App {
    @StateObject private var model = AppModel()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(model)
                .task { await model.start() }
        }
    }
}

enum FeedTab: String, CaseIterable, Identifiable {
    case today
    case papers
    case models
    case news
    case saved

    var id: String { rawValue }

    var title: String {
        switch self {
        case .today: "오늘"
        case .papers: "논문"
        case .models: "모델"
        case .news: "뉴스"
        case .saved: "저장함"
        }
    }

    var symbol: String {
        switch self {
        case .today: "sun.max"
        case .papers: "doc.text"
        case .models: "cpu"
        case .news: "newspaper"
        case .saved: "bookmark"
        }
    }
}

struct RootView: View {
    var body: some View {
        TabView {
            ForEach(FeedTab.allCases) { tab in
                TabStack(tab: tab)
                    .tabItem { Label(tab.title, systemImage: tab.symbol) }
            }
        }
    }
}

struct TabStack: View {
    let tab: FeedTab
    @State private var path: [String] = []

    var body: some View {
        NavigationStack(path: $path) {
            FeedView(tab: tab, tag: nil, onTag: { path.append($0) })
                .navigationDestination(for: String.self) { tag in
                    FeedView(tab: .today, tag: tag, onTag: { path.append($0) })
                }
        }
    }
}
