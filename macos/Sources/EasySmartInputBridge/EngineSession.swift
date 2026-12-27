import Foundation
import CEasySmartInput

/// Copies the response before returning Rust's allocation, including on decode failure.
public func decodeResponseBuffer(_ buffer: EsiBuffer, release: (EsiBuffer) -> Void = esi_buffer_free) throws -> EngineResponse {
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    return try decodeResponseBuffer(buffer, decoder: decoder, release: release)
}

private func decodeResponseBuffer(_ buffer: EsiBuffer, decoder: JSONDecoder,
                                  release: (EsiBuffer) -> Void) throws -> EngineResponse {
    defer { release(buffer) }
    guard let bytes = buffer.data, buffer.len > 0 else { throw EasySmartInputError.engine("Empty engine response") }
    let data = Data(bytesNoCopy: bytes, count: buffer.len, deallocator: .none)
    let response = try decoder.decode(EngineResponse.self, from: data)
    try response.validate()
    return response
}

@MainActor
public final class EngineSession {
    private let handle: OpaquePointer
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()
    private let compact: Bool
    private var cachedPreferences: InputPreferences?

    public init(resourceDirectory: URL, userDataDirectory: URL, compact: Bool = false) throws {
        self.compact = compact
        encoder.keyEncodingStrategy = .convertToSnakeCase
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        var error = EsiBuffer(data: nil, len: 0)
        let pointer = resourceDirectory.path.withCString { resource in
            userDataDirectory.path.withCString { user in esi_engine_create(resource, user, &error) }
        }
        guard let pointer else {
            let response = try decodeResponseBuffer(error)
            throw EasySmartInputError.engine(response.error ?? "Engine initialization failed")
        }
        esi_buffer_free(error)
        handle = pointer
    }
    isolated deinit { esi_engine_destroy(handle) }
    public func handle(_ event: InputEvent) throws -> EngineResponse {
        let data = try encoder.encode(EventRequest(event: event, compact: compact))
        let buffer = data.withUnsafeBytes { bytes in
            esi_engine_handle_event(handle, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
        var response = try decodeResponseBuffer(buffer, decoder: decoder, release: esi_buffer_free)
        if compact {
            if let preferences = response.preferences { cachedPreferences = preferences }
            else { response.preferences = cachedPreferences }
        }
        return response
    }
}
