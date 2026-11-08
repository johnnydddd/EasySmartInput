import Foundation

@MainActor
public final class SessionCoordinator {
    private let engine: EngineSession
    private let client: any TextClient
    private var active = true
    public private(set) var presentation = EngineResponse.empty
    public var onPresentationChange: ((EngineResponse) -> Void)?

    public init(engine: EngineSession, client: any TextClient) {
        self.engine = engine; self.client = client
    }
    public func activate() {
        _ = try? engine.handle(.reset)
        active = true
        presentation = .empty
    }
    @discardableResult
    public func handle(_ event: InputEvent) -> Bool {
        guard active, client.isValid else { cancel(); return false }
        do {
            let response = try engine.handle(event)
            apply(response)
            return response.handled
        } catch {
            cancel()
            presentation.error = error.localizedDescription
            onPresentationChange?(presentation)
            return false
        }
    }
    public func apply(_ response: EngineResponse) {
        guard client.isValid else { return }
        if let commit = response.commitText, !commit.isEmpty { client.insertText(commit) }
        client.setMarkedText(response.preedit,
            selection: NSRange(location: response.selectionUtf16.location, length: response.selectionUtf16.length))
        presentation = response
        onPresentationChange?(response)
    }
    public func commitComposition() {
        guard active else { return }
        guard client.isValid else { cancel(); return }
        _ = handle(.commit)
    }
    public func deactivate() {
        guard active else { return }
        commitComposition()
        cancel()
        active = false
    }
    public func cancel() {
        _ = try? engine.handle(.reset)
        if client.isValid { client.setMarkedText("", selection: NSRange(location: 0, length: 0)) }
        presentation = .empty
        onPresentationChange?(presentation)
    }
}
