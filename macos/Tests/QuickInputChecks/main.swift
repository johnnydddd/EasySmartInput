import Foundation
import CQuickInput
import QuickInputBridge

enum CheckFailure: Error { case failed(String) }
func expect(_ condition: @autoclosure () -> Bool, _ message: String) throws {
    if !condition() { throw CheckFailure.failed(message) }
}

@MainActor
final class RecordingClient: TextClient {
    var isValid = true
    var inserted: [String] = []
    var marked = ""
    var selection = NSRange(location: 0, length: 0)
    func insertText(_ text: String) { inserted.append(text) }
    func setMarkedText(_ text: String, selection: NSRange) { marked = text; self.selection = selection }
}

@main
struct QuickInputChecks {
    @MainActor static func main() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let resources = root.appendingPathComponent("resources")
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent("QuickInputChecks-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: temp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: temp) }
        func engine() throws -> EngineSession {
            try EngineSession(resourceDirectory: resources, userDataDirectory: temp)
        }
        func type(_ text: String, into coordinator: SessionCoordinator) {
            for c in text { _ = coordinator.handle(.key(.character, text: String(c))) }
        }
        var passed = 0
        func run(_ name: String, _ body: () throws -> Void) throws {
            try body(); passed += 1; print("PASS " + name)
        }

        try run("testRealRustRoundTrip") {
            let e = try engine()
            for c in "Python" { _ = try e.handle(.key(.character, text: String(c))) }
            let result = try e.handle(.commit)
            try expect(result.commitText == "Python", "English was changed")
            try expect(result.preedit.isEmpty, "Composition was not cleared")
        }
        try run("testFFIBuffersAreReleasedOnDecodeFailure") {
            let bytes = Array("{}".utf8)
            let buffer = bytes.withUnsafeBufferPointer { qi_engine_handle_event(nil, $0.baseAddress, $0.count) }
            buffer.data![0] = 0xff
            var released = 0
            var rejected = false
            do {
                _ = try decodeResponseBuffer(buffer, release: { released += 1; qi_buffer_free($0) })
            } catch { rejected = true }
            try expect(rejected && released == 1, "Malformed JSON buffer was leaked or accepted")
        }
        try run("testMarkedRangeUsesUTF16") {
            let client = RecordingClient()
            var response = EngineResponse.empty
            response.preedit = "你😀API"
            response.selectionUtf16 = .init(location: 6, length: 0)
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            coordinator.apply(response)
            try expect(client.selection == NSRange(location: 6, length: 0), "Wrong UTF-16 range")
        }
        for sequence in ["commit-first", "deactivate-first", "repeat-deactivate"] {
            try run("testLifecycle-" + sequence) {
                let client = RecordingClient()
                let c = SessionCoordinator(engine: try engine(), client: client)
                type("Python", into: c)
                switch sequence {
                case "commit-first": c.commitComposition(); c.deactivate()
                case "deactivate-first": c.deactivate(); c.commitComposition()
                default: c.deactivate(); c.deactivate()
                }
                try expect(client.inserted == ["Python"], "Composition lost or committed twice")
                try expect(client.marked.isEmpty, "Old marked text remained")
            }
        }
        try run("testTwoClientsNeverShareComposition") {
            let a = RecordingClient(), b = RecordingClient()
            let ca = SessionCoordinator(engine: try engine(), client: a)
            let cb = SessionCoordinator(engine: try engine(), client: b)
            type("Python", into: ca); type("API", into: cb)
            ca.deactivate(); cb.commitComposition()
            try expect(a.inserted == ["Python"] && b.inserted == ["API"], "Cross-client text leak")
        }
        try run("testInvalidClientNeverReceivesAnotherClientsText") {
            let client = RecordingClient()
            let c = SessionCoordinator(engine: try engine(), client: client)
            type("Python", into: c); client.isValid = false; c.deactivate()
            try expect(client.inserted.isEmpty, "Text sent to invalid client")
        }
        try run("testShortcutReturnsFalseAfterCommit") {
            let client = RecordingClient()
            let c = SessionCoordinator(engine: try engine(), client: client)
            type("API", into: c)
            let handled = c.handle(.key(.character, text: "c", modifiers: .init(command: true)))
            try expect(!handled && client.inserted == ["API"] && client.marked.isEmpty, "Shortcut swallowed or duplicate commit")
        }
        try run("testConstructorReportsMissingResources") {
            var rejected = false
            do { _ = try EngineSession(resourceDirectory: temp, userDataDirectory: temp) }
            catch { rejected = true }
            try expect(rejected, "Missing resources accepted")
        }
        print("Swift checks: \(passed) passed")
    }
}
