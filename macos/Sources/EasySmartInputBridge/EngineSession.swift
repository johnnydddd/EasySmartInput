import Foundation
import CEasySmartInput

/// Copies the response before returning Rust's allocation, including on decode failure.
public func decodeResponseBuffer(_ buffer: EsiBuffer, release: (EsiBuffer) -> Void = esi_buffer_free) throws -> EngineResponse {
    defer { release(buffer) }
    guard let bytes = buffer.data, buffer.len > 0 else { throw EasySmartInputError.engine("Empty engine response") }
    let data = Data(bytes: bytes, count: buffer.len)
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    let response = try decoder.decode(EngineResponse.self, from: data)
    try response.validate()
    return response
}

@MainActor
public final class EngineSession {
    private let handle: OpaquePointer
    public init(resourceDirectory: URL, userDataDirectory: URL) throws {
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
    deinit { esi_engine_destroy(handle) }
    public func handle(_ event: InputEvent) throws -> EngineResponse {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        let data = try encoder.encode(EventRequest(event: event))
        let buffer = data.withUnsafeBytes { bytes in
            esi_engine_handle_event(handle, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
        return try decodeResponseBuffer(buffer)
    }
}
