import Foundation
import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    @Published private(set) var refreshing = false
    @Published private(set) var revision = 0
    @Published var message: String?

    private let client: CoreClient?
    private let session: URLSession

    init() {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.urlCache = nil
        session = URLSession(configuration: configuration)
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        do {
            client = try CoreClient(directory: base.appendingPathComponent("Gazette", isDirectory: true))
        } catch {
            client = nil
            message = error.localizedDescription
        }
    }

    func start() async {
        revision += 1
        await refresh(force: false)
    }

    func refresh(force: Bool) async {
        guard let client, !refreshing else { return }
        refreshing = true
        defer { refreshing = false }
        do {
            var failures: [String] = []
            for request in try await client.plan(force: force) {
                let (response, body) = await download(request)
                let report = try await client.ingest(response, body: body)
                if let error = report.error {
                    failures.append("\(report.source): \(error)")
                }
            }
            message = failures.isEmpty ? nil : failures.joined(separator: "\n")
        } catch {
            message = error.localizedDescription
        }
        revision += 1
    }

    private func download(_ request: FetchRequest) async -> (FetchResponse, Data) {
        let failed = FetchResponse(requestId: request.id, status: 0, finalUrl: request.url, headers: [:])
        guard let url = URL(string: request.url) else { return (failed, Data()) }
        var urlRequest = URLRequest(url: url)
        urlRequest.timeoutInterval = Double(request.timeoutMs) / 1000
        for (name, value) in request.headers {
            urlRequest.setValue(value, forHTTPHeaderField: name)
        }
        do {
            let (data, response) = try await session.data(for: urlRequest)
            let http = response as? HTTPURLResponse
            var headers: [String: String] = [:]
            for (name, value) in http?.allHeaderFields ?? [:] {
                if let name = name as? String, let value = value as? String {
                    headers[name] = value
                }
            }
            let finalUrl = response.url?.absoluteString ?? request.url
            return (
                FetchResponse(requestId: request.id, status: http?.statusCode ?? 0, finalUrl: finalUrl, headers: headers),
                data
            )
        } catch {
            return (failed, Data())
        }
    }

    func feed(_ query: FeedQuery) async -> [Card] {
        guard let client else { return [] }
        do {
            return try await client.feed(query).items
        } catch {
            message = error.localizedDescription
            return []
        }
    }

    func record(_ card: Card, _ action: String) async {
        guard let client else { return }
        do {
            _ = try await client.record(UserEvent(itemId: card.id, action: action))
            if action != "impression" && action != "open" {
                revision += 1
            }
        } catch {
            message = error.localizedDescription
        }
    }

    func config() async -> AppConfig? {
        guard let client else { return nil }
        do {
            return try await client.config()
        } catch {
            message = error.localizedDescription
            return nil
        }
    }

    func save(_ config: AppConfig) async -> AppConfig? {
        guard let client else { return nil }
        do {
            let saved = try await client.setConfig(config)
            revision += 1
            return saved
        } catch {
            message = error.localizedDescription
            return nil
        }
    }
}
