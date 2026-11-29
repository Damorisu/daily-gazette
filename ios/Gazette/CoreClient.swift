import Foundation
import GazetteCore

enum GazetteError: LocalizedError {
    case open(String)
    case core(String)

    var errorDescription: String? {
        switch self {
        case .open(let path): "저장 폴더를 열 수 없습니다: \(path)"
        case .core(let message): message
        }
    }
}

actor CoreClient {
    private let handle: OpaquePointer
    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()

    init(directory: URL) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        guard let opened = directory.path.withCString({ gz_open($0) }) else {
            throw GazetteError.open(directory.path)
        }
        handle = opened
    }

    deinit {
        gz_close(handle)
    }

    private static func now() -> Int64 {
        Int64(Date().timeIntervalSince1970)
    }

    private func take(_ raw: UnsafeMutablePointer<CChar>?) -> Data {
        guard let raw else { return Data() }
        defer { gz_string_free(raw) }
        return Data(bytes: raw, count: strlen(raw))
    }

    private func decode<T: Decodable>(_ type: T.Type, _ data: Data) throws -> T {
        if let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           object.count == 1,
           let message = object["error"] as? String {
            throw GazetteError.core(message)
        }
        return try decoder.decode(T.self, from: data)
    }

    private func json<T: Encodable>(_ value: T) throws -> String {
        String(decoding: try encoder.encode(value), as: UTF8.self)
    }

    func plan(force: Bool) throws -> [FetchRequest] {
        try decode(FetchPlan.self, take(gz_fetch_plan(handle, Self.now(), force))).requests
    }

    func ingest(_ response: FetchResponse, body: Data) throws -> IngestReport {
        let meta = try json(response)
        let raw = meta.withCString { metaPointer in
            body.withUnsafeBytes { buffer in
                gz_ingest(
                    handle,
                    metaPointer,
                    buffer.bindMemory(to: UInt8.self).baseAddress,
                    buffer.count,
                    Self.now()
                )
            }
        }
        return try decode(IngestReport.self, take(raw))
    }

    func feed(_ query: FeedQuery) throws -> FeedPage {
        let raw = try json(query).withCString { gz_feed(handle, $0, Self.now()) }
        return try decode(FeedPage.self, take(raw))
    }

    func record(_ event: UserEvent) throws -> Bool {
        let raw = try json(event).withCString { gz_event(handle, $0, Self.now()) }
        return try decode(EventResult.self, take(raw)).recorded
    }

    func config() throws -> AppConfig {
        try decode(AppConfig.self, take(gz_config(handle)))
    }

    func setConfig(_ config: AppConfig) throws -> AppConfig {
        let raw = try json(config).withCString { gz_set_config(handle, $0) }
        return try decode(AppConfig.self, take(raw))
    }
}
