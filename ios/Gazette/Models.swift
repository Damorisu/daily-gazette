import Foundation

struct FetchRequest: Decodable {
    let id: String
    let url: String
    let headers: [String: String]
    let timeoutMs: Int

    enum CodingKeys: String, CodingKey {
        case id, url, headers
        case timeoutMs = "timeout_ms"
    }
}

struct FetchPlan: Decodable {
    let requests: [FetchRequest]
}

struct FetchResponse: Encodable {
    let requestId: String
    let status: Int
    let finalUrl: String
    let headers: [String: String]

    enum CodingKeys: String, CodingKey {
        case status, headers
        case requestId = "request_id"
        case finalUrl = "final_url"
    }
}

struct IngestReport: Decodable {
    let source: String
    let status: Int
    let parsed: Int
    let new: Int
    let updated: Int
    let error: String?
}

struct Signal: Decodable, Hashable {
    let label: String
    let value: Double
}

struct CardLink: Decodable, Hashable {
    let label: String
    let url: String
}

struct Card: Decodable, Identifiable, Hashable {
    let id: String
    let kind: String
    let title: String
    let url: String
    let sources: [String]
    let published: Int64
    let signals: [Signal]
    let tags: [String]
    let keySentence: String?
    let storySize: Int
    let links: [CardLink]
    let saved: Bool
    let exploration: Bool

    enum CodingKeys: String, CodingKey {
        case id, kind, title, url, sources, published, signals, tags, links, saved, exploration
        case keySentence = "key_sentence"
        case storySize = "story_size"
    }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        id = try values.decode(String.self, forKey: .id)
        kind = try values.decode(String.self, forKey: .kind)
        title = try values.decode(String.self, forKey: .title)
        url = try values.decode(String.self, forKey: .url)
        sources = try values.decode([String].self, forKey: .sources)
        published = try values.decode(Int64.self, forKey: .published)
        signals = try values.decode([Signal].self, forKey: .signals)
        tags = try values.decode([String].self, forKey: .tags)
        keySentence = try values.decodeIfPresent(String.self, forKey: .keySentence)
        storySize = try values.decode(Int.self, forKey: .storySize)
        links = try values.decode([CardLink].self, forKey: .links)
        saved = try values.decode(Bool.self, forKey: .saved)
        exploration = (try? values.decode(Bool.self, forKey: .exploration)) ?? false
    }
}

struct Trend: Decodable {
    let term: String
    let count: Int
    let z: Double
}

struct FeedPage: Decodable {
    let trending: [Trend]?
    let tab: String
    let count: Int
    let items: [Card]
}

struct FeedQuery: Encodable {
    var tab: String
    var search: String?
    var tag: String?
    var limit: Int
}

struct UserEvent: Encodable {
    let itemId: String
    let action: String

    enum CodingKeys: String, CodingKey {
        case action
        case itemId = "item_id"
    }
}

struct EventResult: Decodable {
    let recorded: Bool
}

struct FeedSource: Codable, Hashable, Identifiable {
    var name: String
    var url: String
    var kind: String

    var id: String { url }
}

struct AppConfig: Codable {
    var arxivCategories: [String]
    var hfPapers: Bool
    var hfModels: Bool
    var hfSpaces: Bool
    var hackerNews: Bool
    var feeds: [FeedSource]
    var keywords: [String]

    enum CodingKeys: String, CodingKey {
        case feeds, keywords
        case arxivCategories = "arxiv_categories"
        case hfPapers = "hf_papers"
        case hfModels = "hf_models"
        case hfSpaces = "hf_spaces"
        case hackerNews = "hacker_news"
    }
}
