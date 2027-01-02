import Foundation
import AppKit
import CEasySmartInput
import EasySmartInputBridge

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
    func insertText(_ text: String) { inserted.append(text); marked = "" }
    func setMarkedText(_ text: String, selection: NSRange) { marked = text; self.selection = selection }
}

@main
struct EasySmartInputChecks {
    @MainActor static func main() async throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let resources = ProcessInfo.processInfo.environment["EASYSMARTINPUT_TEST_RESOURCES"]
            .map { URL(fileURLWithPath: $0) } ?? root.appendingPathComponent("resources")
        let temp = FileManager.default.temporaryDirectory.appendingPathComponent("EasySmartInputChecks-" + UUID().uuidString)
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
            if let filter = ProcessInfo.processInfo.environment["EASYSMARTINPUT_CHECK_FILTER"], !name.contains(filter) { return }
            try body(); passed += 1; print("PASS " + name)
        }

        try run("testEmojiSmartWidthAndDomainSettings") {
            let profile = temp.appendingPathComponent("feature-settings")
            var preferences = InputPreferences(punctuationWidth: .smart)
            preferences.financeTerms = true
            preferences.additionalDomains = 0xFFFF
            do {
                let session = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
                _ = try session.handle(.updatePreferences(preferences))
                let client = RecordingClient()
                let coordinator = SessionCoordinator(engine: session, client: client)
                type("ej3xu4", into: coordinator)
                try expect(client.marked == "股利", "Finance term did not rank first")
                type("su3", into: coordinator)
                try expect(client.marked == "股利你", "Later typing lost the term")
                _ = coordinator.handle(.key(.literal, text: "!"))
                try expect(client.inserted == ["股利你！"], "Smart punctuation failed")
                type("d9", into: coordinator)
                _ = coordinator.handle(.key(.space))
                type("vup", into: coordinator)
                _ = coordinator.handle(.key(.space))
                _ = coordinator.handle(.key(.down))
                try expect(coordinator.presentation.candidates[1].kind == "emoji", "Missing emoji")
                _ = coordinator.handle(.selectCandidate(1))
                try expect(client.inserted.last == "😊", "Emoji was not committed")
                preferences.emojiEnabled = false
                _ = try session.handle(.updatePreferences(preferences))
            }
            let reopened = try EngineSession(resourceDirectory: resources, userDataDirectory: profile)
            let saved = try reopened.handle(.getPreferences)
            try expect(saved.preferences == preferences, "Feature settings did not survive reopening")
            let backup = try reopened.handle(.getBackup)
            try expect(backup.backup?.preferences == preferences, "Backup lost feature settings")
        }
        try run("testUpdateVersionAndReleaseValidation") {
            let old = try AppReleaseVersion(version: "0.4.9", build: 36)
            let newer = try AppReleaseVersion(version: "0.4.12", build: 39)
            let nextBuild = try AppReleaseVersion(version: "0.4.12", build: 40)
            try expect(old < newer && newer < nextBuild, "Version comparison is not numeric")
            try expect((try? AppReleaseVersion(version: "0.4.bad", build: 1)) == nil, "Invalid version accepted")
            let name = "EasySmartInput-0.4.12-arm64-dev.dmg"
            let asset: [String: Any] = [
                "name": name, "size": 1024, "digest": "sha256:" + String(repeating: "a", count: 64),
                "browser_download_url": "https://github.com/johnnydddd/EasySmartInput/releases/download/v0.4.12/" + name
            ]
            let windowsName = "EasySmartInput-0.4.12-windows-x64-preview.msi"
            let windows: [String: Any] = [
                "name": windowsName, "size": 2048, "digest": "sha256:" + String(repeating: "b", count: 64),
                "browser_download_url": "https://github.com/johnnydddd/EasySmartInput/releases/download/v0.4.12/" + windowsName
            ]
            let payload = try JSONSerialization.data(withJSONObject: [
                "tag_name": "v0.4.12", "draft": false, "prerelease": false, "assets": [windows, asset]
            ])
            guard case .available(let update) = try GitHubUpdateService.validateRelease(payload, version: newer) else {
                throw CheckFailure.failed("Valid release was rejected")
            }
            try expect(update.sha256 == String(repeating: "a", count: 64), "Incorrect update digest")
            try expect(update.downloadURL.lastPathComponent == name, "Mixed release did not select the macOS DMG")
            var invalid = asset
            invalid["browser_download_url"] = "https://example.com/" + name
            let unsafe = try JSONSerialization.data(withJSONObject: ["tag_name": "v0.4.12", "draft": false, "prerelease": false, "assets": [invalid]])
            let rejected = try GitHubUpdateService.validateRelease(unsafe, version: newer)
            try expect(rejected == .pendingRelease(newer), "Unexpected release origin accepted")
        }
        try run("testProfileRenamePreservesExistingData") {
            let previous = temp.appendingPathComponent("legacy-profile")
            let destination = temp.appendingPathComponent("new-profile")
            let models = previous.appendingPathComponent("Models")
            try FileManager.default.createDirectory(at: models, withIntermediateDirectories: true)
            let original = Data("existing profile".utf8)
            try original.write(to: previous.appendingPathComponent("user.sqlite3"))
            try original.write(to: models.appendingPathComponent("test-model"))
            _ = try EasySmartInputDataLocation.migrate(from: previous, to: destination)
            try expect(!FileManager.default.fileExists(atPath: previous.path), "Legacy folder was not moved")
            let database = try Data(contentsOf: destination.appendingPathComponent("user.sqlite3"))
            let model = try Data(contentsOf: destination.appendingPathComponent("Models/test-model"))
            try expect(database == original && model == original, "Profile migration lost data")
            _ = try EasySmartInputDataLocation.migrate(from: previous, to: destination)
            try expect(FileManager.default.fileExists(atPath: destination.path), "Repeat migration changed destination")
            try FileManager.default.createDirectory(at: previous, withIntermediateDirectories: true)
            _ = try EasySmartInputDataLocation.migrate(from: previous, to: destination)
            try expect(FileManager.default.fileExists(atPath: previous.path), "Existing destination improperly removed legacy folder")
        }
        try run("testMixedFirstToneThroughMacKeyMapper") {
            let client = RecordingClient()
            let installedResources = ProcessInfo.processInfo.environment["EASYSMARTINPUT_CHECK_RESOURCES"]
                .map { URL(fileURLWithPath: $0) } ?? resources
            let e = try EngineSession(resourceDirectory: installedResources, userDataDirectory: temp)
            let coordinator = SessionCoordinator(engine: e, client: client)
            let codes: [Character: UInt16] = ["r":15, "u":32, "0":29, "3":20, "g":5, "l":37,
                "e":14, "o":31, "z":6, "8":28, " ":49, "/":44]
            for c in "ru03gl3errorz8 g/ " {
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                    timestamp: 0, windowNumber: 0, context: nil, characters: String(c),
                    charactersIgnoringModifiers: String(c), isARepeat: false, keyCode: codes[c]!)!
                try expect(coordinator.handle(event), "Key escaped the engine")
                try expect(client.inserted.isEmpty, "Premature commit: " + client.inserted.joined())
            }
            try expect(client.marked == "減少 error發生", "Incorrect preedit: " + client.marked)
            _ = coordinator.handle(.key(.enter))
            try expect(client.inserted == ["減少 error發生"], "Incorrect confirmed text")
        }
        try run("testRealRustRoundTrip") {
            let e = try engine()
            for c in "Python" { _ = try e.handle(.key(.character, text: String(c))) }
            let result = try e.handle(.commit)
            try expect(result.commitText == "Python", "English was changed")
            try expect(result.preedit.isEmpty, "Composition was not cleared")
        }
        try run("testRawCandidateShowsItsInput") {
            let e = try engine()
            for c in "su3cl3" { _ = try e.handle(.key(.character, text: String(c))) }
            let response = try e.handle(.key(.down))
            guard let raw = response.candidates.first(where: { $0.kind == "raw" }) else {
                throw CheckFailure.failed("Raw candidate missing")
            }
            try expect(raw.menuTitle == "cl3" && raw.text == "你cl3", "Raw candidate must be scoped to the current syllable")
        }
        try run("testLiteralSpaceKeepsMarkedTextUntilEnter") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            for character in "g3m/4 Python su3cl3" {
                _ = coordinator.handle(character == " " ? .key(.space) : .key(.character, text: String(character)))
                try expect(client.inserted.isEmpty, "Space prematurely committed the composition")
            }
            try expect(client.marked == "使用 Python 你好", "Spaces or Chinese conversion were lost")
            _ = coordinator.handle(.key(.enter))
            try expect(client.inserted == ["使用 Python 你好"], "Enter did not commit the whole composition once")
        }
        try run("testEnglishSpacingKeepsTheEntireSentenceMarked") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            for character in "g3m/4Pythonru03gl3APIz8 g/ " {
                _ = coordinator.handle(character == " " ? .key(.space) : .key(.character, text: String(character)))
                try expect(client.inserted.isEmpty, "English spacing prematurely committed text")
            }
            try expect(client.marked == "使用 Python減少 API發生", "English should only gain a leading boundary space")
            _ = coordinator.handle(.key(.enter))
            try expect(client.inserted == ["使用 Python減少 API發生"], "Committed spacing differs from preedit")
        }
        try run("testSettingsPreferencesWireRoundTrip") {
            let e = try engine()
            let r = try e.handle(.updatePreferences(.init(punctuationWidth: .full, snippetsEnabled: false)))
            try expect(r.preferences == InputPreferences(punctuationWidth: .full, snippetsEnabled: false),
                "Swift preferences were not encoded with the Rust wire keys")
            _ = try e.handle(.updatePreferences(.init()))
        }
        try run("testFFIBuffersAreReleasedOnDecodeFailure") {
            let bytes = Array("{}".utf8)
            let buffer = bytes.withUnsafeBufferPointer { esi_engine_handle_event(nil, $0.baseAddress, $0.count) }
            buffer.data![0] = 0xff
            var released = 0
            var rejected = false
            do {
                _ = try decodeResponseBuffer(buffer, release: { released += 1; esi_buffer_free($0) })
            } catch { rejected = true }
            try expect(rejected && released == 1, "Malformed JSON buffer was leaked or accepted")
        }
        try run("testMarkedTextUsesUnderlineWithoutSelectionBackground") {
            let text = "使用API妳好"
            let range = NSRange(location: 5, length: 1)
            guard let styled = styledMarkedText(text, selection: range) as? NSAttributedString,
                  let composing = styledMarkedText(text, selection: NSRange(location: 7, length: 0)) as? NSAttributedString else {
                throw EasySmartInputError.engine("Missing attributed marked text")
            }
            try expect(styled.string == text, "Marked text changed")
            try expect(styled.attribute(.backgroundColor, at: 5, effectiveRange: nil) == nil,
                "Selected word has a background")
            try expect(styled.attribute(.foregroundColor, at: 5, effectiveRange: nil) == nil,
                "Selected word has a forced foreground color")
            try expect(styled.attribute(.underlineStyle, at: 5, effectiveRange: nil) as? Int == NSUnderlineStyle.thick.rawValue,
                "Selected word lacks a thick underline")
            try expect(styled.attribute(.underlineStyle, at: 4, effectiveRange: nil) as? Int == NSUnderlineStyle.single.rawValue,
                "Other marked text lacks a thin underline")
            try expect(composing.attribute(.underlineStyle, at: 0, effectiveRange: nil) as? Int == NSUnderlineStyle.single.rawValue,
                "Ordinary composition lacks an underline")
            try expect(markedCaretRange(text, selection: range) == NSRange(location: 5, length: 0),
                "Caret should precede the highlighted character")
            try expect(markedCaretRange("特殊的文字", selection: NSRange(location: 3, length: 1))
                == NSRange(location: 3, length: 0), "Caret should be before 文")
        }
        try run("testTabTogglesAmbiguousNumberWithoutCommit") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            type("su3cl304", into: coordinator)
            let original = client.marked
            let tab = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, characters: "\t",
                charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48)!
            try expect(coordinator.handle(tab) && client.marked == "你好04",
                "Tab failed to select the original digits")
            try expect(coordinator.handle(tab) && client.marked == original && client.inserted.isEmpty,
                "Tab should restore the reading without committing")
        }
        try run("testPhysicalEditingKeysStayInsideComposition") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            @MainActor func key(_ code: UInt16, _ symbol: String) -> Bool {
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.function],
                    timestamp: 0, windowNumber: 0, context: nil, characters: symbol,
                    charactersIgnoringModifiers: symbol, isARepeat: false, keyCode: code)!
                return coordinator.handle(event)
            }
            type("g3m/4APIsu3cl3", into: coordinator)
            try expect(key(115, "\u{F729}") && client.selection.location == 0, "Home sent the composition")
            try expect(key(117, "\u{F728}") && client.marked == "用 API你好", "Forward delete lost the suffix")
            try expect(key(119, "\u{F72B}") && client.inserted.isEmpty, "End sent the composition")
            try expect(key(117, "\u{F728}") && client.marked == "用 API你好", "Delete escaped into host text")
            _ = coordinator.handle(.key(.enter))
            try expect(client.inserted == ["用 API你好"], "Editing keys committed more than once")
            try expect(!key(117, "\u{F728}"), "Empty composition swallowed Delete")
        }
        try run("testPhysicalArrowsAndBackspaceEditHighlightedText") {
            let client = RecordingClient()
            let session = try engine()
            var prefs = InputPreferences()
            prefs.candidatePageSize = 3
            _ = try session.handle(.updatePreferences(prefs))
            let coordinator = SessionCoordinator(engine: session, client: client)
            @MainActor func key(_ code: UInt16, _ symbol: String) -> Bool {
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                    timestamp: 0, windowNumber: 0, context: nil, characters: symbol,
                    charactersIgnoringModifiers: symbol, isARepeat: false, keyCode: code)!
                return coordinator.handle(event)
            }
            type("g3m/4APIsu3cl3", into: coordinator)
            try expect(key(123, "\u{F702}") && client.selection == NSRange(location: 7, length: 1),
                "First Left did not highlight 好")
            let openingKeys: [(UInt16, String)] = [(126, "\u{F700}"), (125, "\u{F701}")]
            for (code, symbol) in openingKeys {
                try expect(key(code, symbol) && coordinator.presentation.candidatesVisible
                    && coordinator.presentation.candidates.count > prefs.candidatePageSize
                    && coordinator.presentation.selectedIndex == 0, "Candidates did not open on the first page")
                try expect(key(53, "\u{1B}") && client.selection == NSRange(location: 7, length: 1),
                    "Closing candidates did not restore 好")
            }
            try expect(key(124, "\u{F703}") && client.selection == NSRange(location: 8, length: 0),
                "Right arrow did not move to the end caret")
            try expect(key(123, "\u{F702}") && client.selection == NSRange(location: 7, length: 1),
                "Left arrow did not return to 好")
            try expect(key(123, "\u{F702}") && client.selection == NSRange(location: 6, length: 1),
                "Left arrow did not highlight 你")
            try expect(key(51, "\u{7F}") && client.marked == "使用 AP你好"
                && client.selection == NSRange(location: 5, length: 1) && client.inserted.isEmpty,
                "Backspace did not delete I and keep 你 highlighted")
            try expect(key(36, "\r") && client.inserted == ["使用 AP你好"], "Edited text did not commit once")
        }
        try run("testMiddleCandidateSelectionPreservesMarkedSentence") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            type("g3m/4APIsu3cl3", into: coordinator)
            _ = coordinator.handle(.key(.left))
            _ = coordinator.handle(.key(.left))
            try expect(client.marked == "使用 API你好" && client.selection == NSRange(location: 6, length: 1),
                "Middle caret did not move within marked text")
            _ = coordinator.handle(.key(.down))
            let index = coordinator.presentation.candidates.firstIndex {
                $0.menuTitle == "妳" && $0.text == "使用API妳好"
            }
            try expect(index != nil, "Middle candidate unavailable")
            _ = coordinator.handle(.selectCandidate(index!))
            try expect(client.marked == "使用 API妳好" && client.inserted.isEmpty,
                "Middle selection committed or corrupted the rest of the sentence")
            _ = coordinator.handle(.key(.enter))
            try expect(client.inserted == ["使用 API妳好"], "Edited sentence did not commit")
        }
        try run("testTypingAtMiddleCaretInsertsWithoutCommit") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            for character in "ji3y/ ru8 u 2j04jp6y4" {
                _ = coordinator.handle(character == " " ? .key(.space) : .key(.character, text: String(character)))
            }
            try expect(client.marked == "我增加一段文字", "Initial sentence did not compose")
            for _ in 0..<6 { _ = coordinator.handle(.key(.left)) }
            try expect(client.selection == NSRange(location: 1, length: 1), "Cursor did not select 增")
            type("vu;3", into: coordinator)
            try expect(client.marked == "我想增加一段文字" && client.inserted.isEmpty,
                       "Insertion moved or committed the sentence")
            try expect(client.selection == NSRange(location: 2, length: 0), "Caret did not follow the inserted word")
            _ = coordinator.handle(.key(.enter))
            try expect(client.inserted == ["我想增加一段文字"], "Edited sentence did not commit once")
        }
        try run("testExpandVerticalCandidatesAndSelectByColumn") {
            let client = RecordingClient()
            let session = try engine()
            var prefs = InputPreferences()
            prefs.candidatePageSize = 3
            _ = try session.handle(.updatePreferences(prefs))
            let coordinator = SessionCoordinator(engine: session, client: client)
            type("g4", into: coordinator)
            _ = coordinator.handle(.key(.down))
            let options = coordinator.presentation.candidates
            try expect(options.count > 12, "Expected multiple expanded pages")
            let right = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.function],
                timestamp: 0, windowNumber: 0, context: nil, characters: "\u{F703}",
                charactersIgnoringModifiers: "\u{F703}", isARepeat: false, keyCode: 124)!
            try expect(coordinator.handle(right) && coordinator.presentation.candidateColumns == 4
                && coordinator.presentation.selectedIndex == 0, "Expansion moved the selection")
            _ = coordinator.handle(.key(.pageDown))
            try expect(coordinator.presentation.selectedIndex == 12, "Expanded page size mismatch")
            _ = coordinator.handle(.key(.pageUp))
            _ = coordinator.handle(.key(.left))
            try expect(coordinator.presentation.candidateColumns == 1, "First column did not collapse")
            for _ in 0..<4 { _ = coordinator.handle(right) }
            try expect(coordinator.presentation.selectedIndex == 9, "Cannot reach fourth column")
            let two = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, characters: "2",
                charactersIgnoringModifiers: "2", isARepeat: false, keyCode: 19)!
            try expect(coordinator.handle(two) && client.marked == options[10].text
                && client.inserted.isEmpty, "Number key picked the wrong column")
            _ = coordinator.handle(.key(.down))
            try expect(coordinator.presentation.candidateColumns == 1, "Expansion leaked into next menu")
            _ = try session.handle(.updatePreferences(.init()))
        }
        try run("testCandidateNumbersRespectVisiblePageAndKeypad") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            type("su3", into: coordinator)
            _ = coordinator.handle(.key(.down))
            let original = client.marked
            let target = coordinator.presentation.candidates[1].text
            let unused = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, characters: "9",
                charactersIgnoringModifiers: "9", isARepeat: false, keyCode: 25)!
            try expect(coordinator.handle(unused) && coordinator.presentation.candidatesVisible
                && client.marked == original, "Unused candidate number changed the composition")
            let keypad = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad],
                timestamp: 0, windowNumber: 0, context: nil, characters: "2",
                charactersIgnoringModifiers: "2", isARepeat: false, keyCode: 84)!
            try expect(coordinator.handle(keypad) && client.marked == target && client.inserted.isEmpty,
                "Numeric keypad did not choose the second candidate")
        }
        try run("testNumericKeypadOutputsLiteralDigitsAndOperators") {
            let e = try engine()
            // 數字鍵盤 0-9 與運算符號在一般輸入時必須直接送出字面數字／符號，不可映射為注音（例如 1 不可變成 ㄅ）
            let cases: [(UInt16, String)] = [
                (83, "1"), (84, "2"), (85, "3"), (86, "4"), (87, "5"),
                (88, "6"), (89, "7"), (91, "8"), (92, "9"), (82, "0"),
                (65, "."), (67, "*"), (69, "+"), (75, "/"), (78, "-"), (81, "=")
            ]
            for (code, expected) in cases {
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad],
                    timestamp: 0, windowNumber: 0, context: nil, characters: expected,
                    charactersIgnoringModifiers: expected, isARepeat: false, keyCode: code)!
                guard let mapped = InputEventMapper.convert(event) else {
                    throw EasySmartInputError.engine("Numeric keypad keyCode \(code) was not mapped")
                }
                let r = try e.handle(mapped)
                try expect(r.handled && r.commitText == expected && r.preedit.isEmpty,
                    "Numeric keypad keyCode \(code) produced commit=\(String(describing: r.commitText)) preedit=\(r.preedit) instead of \(expected)")
            }
            // 即使在全形標點模式下，數字鍵盤的 1 與小數點／運算符也必須輸出正確數字（1 絕不變 ㄅ）
            let fullPrefs = InputPreferences(punctuationWidth: .full)
            _ = try e.handle(.updatePreferences(fullPrefs))
            let num1 = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.numericPad],
                timestamp: 0, windowNumber: 0, context: nil, characters: "1",
                charactersIgnoringModifiers: "1", isARepeat: false, keyCode: 83)!
            let r1 = try e.handle(InputEventMapper.convert(num1)!)
            try expect(r1.handled && r1.commitText == "1" && r1.preedit.isEmpty,
                "Numeric keypad 1 under full-width mode produced \(String(describing: r1.commitText)) / \(r1.preedit)")
            _ = try e.handle(.updatePreferences(.init()))
        }
        try run("testNumberKeySelectsLocallyThenEnterCommits") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            type("su3cl3", into: coordinator)
            _ = coordinator.handle(.key(.down))
            guard let candidate = coordinator.presentation.candidates.first else {
                throw EasySmartInputError.engine("Missing candidate")
            }
            let digit = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, characters: "1",
                charactersIgnoringModifiers: "1", isARepeat: false, keyCode: 18)!
            try expect(coordinator.handle(digit), "Candidate number was not handled")
            try expect(client.marked == candidate.text && client.inserted.isEmpty,
                "Selecting a candidate committed the sentence")
            _ = coordinator.handle(.key(.enter))
            try expect(client.inserted == [candidate.text], "Enter did not confirm the full sentence")
        }
        try run("testInvalidDesktopCornersCannotAnchorAIHint") {
            let screen = NSRect(x: 0, y: 0, width: 1710, height: 1107)
            let window = NSRect(x: 0, y: 65, width: 1710, height: 1008)
            let bottomLeft = NSRect(x: 0, y: 0, width: 1, height: 18)
            let topLeft = NSRect(x: 0, y: 1089, width: 1, height: 18)
            let originLike = NSRect(x: 0, y: 1000, width: 1, height: 18)
            let correct = NSRect(x: 620, y: 201, width: 14, height: 20)
            try expect(TextAnchorResolver.resolve([bottomLeft, topLeft, originLike], screens: [screen],
                window: window, primaryScreenTop: screen.maxY) == nil, "Accepted a desktop origin sentinel")
            try expect(TextAnchorResolver.resolve([bottomLeft, correct], screens: [screen],
                window: window, primaryScreenTop: screen.maxY) == correct, "Ignored valid text anchor")
            let topWindow = NSRect(x: 300, y: 700, width: 800, height: 300)
            let quartzCaret = NSRect(x: 650, y: 200, width: 1, height: 24)
            let expected = NSRect(x: 650, y: 883, width: 1, height: 24)
            try expect(TextAnchorResolver.resolve([quartzCaret], screens: [screen],
                window: topWindow, primaryScreenTop: screen.maxY) == expected, "Quartz global coordinate conversion failed")
            let secondary = NSRect(x: -1920, y: -120, width: 1920, height: 1080)
            let secondaryCaret = NSRect(x: -800, y: 300, width: 1, height: 22)
            try expect(TextAnchorResolver.resolve([secondaryCaret], screens: [screen, secondary],
                window: nil, primaryScreenTop: screen.maxY) == secondaryCaret, "Rejected a valid secondary-screen caret")
        }
        try run("testAISelectionNoticeAnchorsToWordAndUsesUTF16") {
            let notice = AiSelectionNotice(text: "再", rangeUtf16: .init(location: 3, length: 1))
            try expect(notice.matches("😀我再試一次"), "Changed word UTF-16 range did not match")
            try expect(!notice.matches("😀我在試一次"), "Stale AI notice was retained")
            let screen = NSRect(x: 0, y: 0, width: 500, height: 400)
            let anchor = NSRect(x: 260, y: 100, width: 16, height: 18)
            let hint = CandidateLayout.aiHintFrame(anchor: anchor, screen: screen,
                size: NSSize(width: 58, height: 23))
            try expect(hint.minY > anchor.maxY && hint.midX == anchor.midX,
                "AI hint did not sit above target word")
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
        try run("testEnglishSpacingPreservesUtf16HintAndSelection") {
            let client = RecordingClient()
            let coordinator = SessionCoordinator(engine: try engine(), client: client)
            var response = EngineResponse.empty
            response.preedit = "😀用API改好"
            response.selectionUtf16 = .init(location: 6, length: 1)
            response.aiSelectionNotice = .init(text: "改", rangeUtf16: .init(location: 6, length: 1))
            coordinator.apply(response)
            try expect(client.marked == "😀用 API改好", "Incorrect UTF-16 spacing")
            try expect(client.selection == NSRange(location: 7, length: 1), "Selection did not follow inserted space")
            try expect(coordinator.presentation.aiSelectionNotice?.matches(client.marked) == true,
                       "AI hint did not follow its word")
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
        try run("testOnlyTypedEnglishIsPresented") {
            let e = try engine()
            var response = EngineResponse.empty
            for c in "Pyt" { response = try e.handle(.key(.character, text: String(c))) }
            try expect(response.preedit == "Pyt", "Prefix was expanded")
            try expect(response.candidates.filter { $0.kind == "raw" }.allSatisfy { $0.text == "Pyt" }, "Unrequested English candidate")
        }
        try run("testLanguageKeyCommitsCompositionAndSwitchesToDirectEnglish") {
            let client = RealTextClient()
            client.view.string = "prefix "
            client.view.setSelectedRange(NSRange(location: 7, length: 0))
            let c = SessionCoordinator(engine: try engine(), client: client)
            type("g3m/4", into: c)
            let raw = CGEvent(keyboardEventSource: nil, virtualKey: 57, keyDown: true)!
            raw.type = .flagsChanged
            raw.flags = .maskAlphaShift
            guard let event = NSEvent(cgEvent: raw), let input = InputEventMapper.convert(event) else {
                throw CheckFailure.failed("The 中／英 key was not recognized")
            }
            try expect(c.handle(input), "Language toggle was passed through")
            try expect(client.view.string == "prefix 使用" && !client.view.hasMarkedText(), "Switching lost or duplicated composition")
            type("su3PythonAPI", into: c)
            try expect(client.view.string == "prefix 使用su3PythonAPI" && !client.view.hasMarkedText(),
                "English mode decoded Zhuyin or buffered letters")
            raw.flags = []
            _ = c.handle(InputEventMapper.convert(NSEvent(cgEvent: raw)!)!)
            type("su3", into: c)
            try expect(c.presentation.candidates.contains { $0.text == "你" }, "Second language toggle failed to restore mixed mode")
        }
        try run("testLanguageKeyDuplicateFlagsDoNotToggleTwice") {
            let client = RealTextClient()
            let c = SessionCoordinator(engine: try engine(), client: client)
            let raw = CGEvent(keyboardEventSource: nil, virtualKey: 57, keyDown: true)!
            raw.type = .flagsChanged
            raw.flags = NSEvent.modifierFlags.contains(.capsLock) ? [] : .maskAlphaShift
            _ = c.handle(NSEvent(cgEvent: raw)!)
            _ = c.handle(NSEvent(cgEvent: raw)!) // Some keyboards send the same flags on release.
            try expect(c.presentation.inputMode == .english, "A repeated modifier event toggled the language twice")
            try expect(client.view.string == "keep selected text" && client.view.selectedRange() == NSRange(location: 5, length: 8),
                "Switching an empty composition changed selected host text")
            type("su3", into: c)
            try expect(client.view.string == "keep su3 text" && !client.view.hasMarkedText(), "English mode did not insert at the selected range")
            raw.flags = raw.flags.isEmpty ? .maskAlphaShift : []
            _ = c.handle(NSEvent(cgEvent: raw)!)
            try expect(c.presentation.inputMode == .mixed, "The next key press did not return to mixed mode")
        }
        try run("testLanguageKeyKeepsShiftCaseAndNativeShortcuts") {
            let e = try engine()
            _ = try e.handle(.toggleInputMode)
            for (flags, native, basic, expected): (NSEvent.ModifierFlags, String, String, String) in [
                ([.capsLock], "S", "s", "s"), ([.capsLock, .shift], "s", "S", "S")
            ] {
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                    timestamp: 0, windowNumber: 0, context: nil, characters: native,
                    charactersIgnoringModifiers: basic, isARepeat: false, keyCode: 1)!
                let r = try e.handle(InputEventMapper.convert(event)!)
                try expect(r.commitText == expected, "Language switching changed letter case")
            }
            for modifier in [CGEventFlags.maskCommand, .maskControl, .maskAlternate, .maskShift] {
                let raw = CGEvent(keyboardEventSource: nil, virtualKey: 57, keyDown: true)!
                raw.type = .flagsChanged; raw.flags = [.maskAlphaShift, modifier]
                try expect(InputEventMapper.convert(NSEvent(cgEvent: raw)!) == nil, "A modifier shortcut toggled the language")
            }
        }
        try run("testNativeMouseClickCommitsBeforePassthrough") {
            let client = RecordingClient()
            let c = SessionCoordinator(engine: try engine(), client: client)
            type("Python", into: c)
            let event = NSEvent.mouseEvent(with: .leftMouseDown, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
            try expect(!c.handle(event), "Host mouse click was consumed")
            try expect(client.inserted == ["Python"] && client.marked.isEmpty, "Mouse click did not commit before moving selection")
            c.commitComposition()
            try expect(client.inserted == ["Python"], "Mouse click duplicated composition")
        }
        try run("testEnglishModeSurvivesCancelAndSessionReactivation") {
            let client = RecordingClient()
            let c = SessionCoordinator(engine: try engine(), client: client)
            _ = c.handle(.toggleInputMode)
            c.cancel()
            try expect(c.presentation.inputMode == .english, "Cancel reset the visible mode but not the engine")
            c.deactivate(); c.activate()
            try expect(c.presentation.inputMode == .english, "Reactivation lost the visible English mode")
            type("su3", into: c)
            try expect(client.inserted == ["s", "u", "3"] && client.marked.isEmpty, "Reactivation changed the input behavior")
            let other = SessionCoordinator(engine: try engine(), client: RecordingClient())
            try expect(other.presentation.inputMode == .mixed, "Another session inherited a mode unexpectedly")
        }
        try run("testPanelFitsVisibleFrame") {
            for screen in [NSRect(x: 0, y: 0, width: 1920, height: 1080), NSRect(x: -1440, y: 0, width: 1440, height: 900)] {
                let caret = NSRect(x: screen.maxX - 10, y: 5, width: 1, height: 20)
                let frame = CandidateLayout.frame(caret: caret, screen: screen, size: NSSize(width: 360, height: 220))
                try expect(screen.contains(frame), "Candidate panel escaped the visible screen")
                try expect(frame.minY >= caret.maxY, "Bottom-edge candidate panel was not placed above caret")
            }
        }
        try run("testClosingCandidatesKeepsPreedit") {
            let e = try engine()
            let client = RecordingClient()
            let c = SessionCoordinator(engine: e, client: client)
            type("su3", into: c)
            let before = c.presentation.preedit
            _ = c.handle(.key(.down))
            try expect(c.presentation.candidatesVisible, "Candidate panel did not open")
            _ = c.handle(.key(.escape))
            try expect(!c.presentation.candidatesVisible && c.presentation.preedit == before, "Escape lost composition")
        }
        try run("testMacKeyMappingPreservesCaseAndToneSpace") {
            let e = try engine()
            let upper = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.shift],
                timestamp: 0, windowNumber: 0, context: nil, characters: "P",
                charactersIgnoringModifiers: "p", isARepeat: false, keyCode: 35)!
            let response = try e.handle(InputEventMapper.convert(upper)!)
            try expect(response.preedit == "P", "Shift case was lost")
            _ = try e.handle(.reset)
            for (text, code) in [("d", UInt16(2)), ("9", UInt16(25)), (" ", UInt16(49))] {
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                    timestamp: 0, windowNumber: 0, context: nil, characters: text,
                    charactersIgnoringModifiers: text, isARepeat: false, keyCode: code)!
                let r = try e.handle(InputEventMapper.convert(event)!)
                if code == 49 { try expect(r.preedit == "開" && r.commitText == nil, "Tone-space mapping is incorrect") }
            }
        }
        try run("testBopomofoKeyboardEventsUsePhysicalQWERTY") {
            let e = try engine()
            for (text, code) in [("ㄕ", UInt16(5)), ("ˇ", UInt16(20))] {
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                    timestamp: 0, windowNumber: 0, context: nil, characters: text,
                    charactersIgnoringModifiers: text, isARepeat: false, keyCode: code)!
                _ = try e.handle(InputEventMapper.convert(event)!)
            }
            let r = try e.handle(.key(.down))
            try expect(r.candidatesVisible && r.candidates.contains { $0.text == "使" }, "Existing Bopomofo keyboard layout bypassed the Rust engine")
            let unicode = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, characters: "あ",
                charactersIgnoringModifiers: "あ", isARepeat: false, keyCode: 0)!
            let pass = try e.handle(InputEventMapper.convert(unicode)!)
            try expect(!pass.handled, "Unrelated Unicode text was rewritten")
        }
        try run("testAllKeycapPunctuationCommitsHalfwidthImmediately") {
            let e = try engine()
            let keycaps: [(UInt16, String, String)] = [
                (18,"1","!"), (19,"2","@"), (20,"3","#"), (21,"4","$"), (23,"5","%"),
                (22,"6","^"), (26,"7","&"), (28,"8","*"), (25,"9","("), (29,"0",")"),
                (27,"-","_"), (24,"=","+"), (33,"[","{"), (30,"]","}"), (42,"\\","|"),
                (41,";",":"), (39,"'","\""), (43,",","<"), (47,".",">"), (44,"/","?"), (50,"`","~")
            ]
            for (code, lower, upper) in keycaps {
                let variants: [(NSEvent.ModifierFlags, String, String)] = [
                    ([.shift], upper, upper), ([.option], "´", lower),
                    ([.option, .shift], "", upper)
                ]
                for (flags, native, expected) in variants {
                    let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                        timestamp: 0, windowNumber: 0, context: nil, characters: native,
                        charactersIgnoringModifiers: lower, isARepeat: false, keyCode: code)!
                    let r = try e.handle(InputEventMapper.convert(event)!)
                    try expect(r.handled && r.commitText == expected && r.preedit.isEmpty,
                        "Keycode \(code), modifiers \(flags.rawValue) did not immediately commit \(expected)")
                    let after = try e.handle(.commit)
                    try expect(after.commitText == nil, "Symbol was committed twice")
                }
            }
        }
        try run("testKeycapPunctuationReplacesOnlyOwnedMarkedText") {
            let client = RealTextClient()
            client.view.string = "prefix "
            client.view.setSelectedRange(NSRange(location: 7, length: 0))
            let c = SessionCoordinator(engine: try engine(), client: client)
            type("g3m/4", into: c)
            let symbol = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.shift],
                timestamp: 0, windowNumber: 0, context: nil, characters: "<",
                charactersIgnoringModifiers: ",", isARepeat: false, keyCode: 43)!
            try expect(c.handle(InputEventMapper.convert(symbol)!), "Symbol was passed through")
            c.commitComposition()
            try expect(client.view.string == "prefix 使用<" && !client.view.hasMarkedText(),
                "Punctuation duplicated or replaced the wrong text")
            client.view.setSelectedRange(NSRange(location: 0, length: 6))
            _ = c.handle(InputEventMapper.convert(symbol)!)
            try expect(client.view.string == "< 使用<", "Literal failed to replace the selected host text once")
        }
        try run("testOptionShortcutsOutsideKeycapMappingPassThrough") {
            let e = try engine()
            let shortcuts: [(UInt16, NSEvent.ModifierFlags, String)] = [
                (8, [.option], "ç"), (8, [.option, .shift], "Ç"), (123, [.option], ""),
                (18, [.command, .option, .shift], "!"), (43, [.control, .option], ",")
            ]
            for (code, flags, text) in shortcuts {
                for c in "API" { _ = try e.handle(.key(.character, text: String(c))) }
                let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                    timestamp: 0, windowNumber: 0, context: nil, characters: text,
                    charactersIgnoringModifiers: text, isARepeat: false, keyCode: code)!
                let r = try e.handle(InputEventMapper.convert(event)!)
                try expect(!r.handled && r.commitText == "API" && r.preedit.isEmpty,
                    "Native shortcut was consumed or rewritten")
            }
        }
        try run("testEmptyCompositionPreservesRealTextSelection") {
            for action in ["left", "right", "tab", "shortcut", "commit", "deactivate", "cancel", "activate"] {
                let client = RealTextClient()
                let c = SessionCoordinator(engine: try engine(), client: client)
                switch action {
                case "left": _ = c.handle(.key(.left))
                case "right": _ = c.handle(.key(.right))
                case "tab": _ = c.handle(.key(.tab))
                case "shortcut": _ = c.handle(.key(.character, text: "c", modifiers: .init(command: true)))
                case "commit": c.commitComposition()
                case "deactivate": c.deactivate()
                case "cancel": c.cancel()
                default: c.activate()
                }
                try expect(client.view.string == "keep selected text", action + " deleted selected host text")
                try expect(client.view.selectedRange() == NSRange(location: 5, length: 8), action + " changed host selection")
            }
        }
        try run("testCancelClearsOnlyOwnedComposition") {
            let client = RealTextClient()
            client.view.string = "prefix "
            client.view.setSelectedRange(NSRange(location: 7, length: 0))
            let c = SessionCoordinator(engine: try engine(), client: client)
            type("API", into: c)
            try expect(client.view.hasMarkedText(), "Composition was not marked")
            c.cancel()
            try expect(client.view.string == "prefix ", "Cancel failed to remove owned composition")
            client.view.setSelectedRange(NSRange(location: 0, length: 6))
            c.cancel()
            try expect(client.view.string == "prefix ", "Repeated cancel removed host text")
        }
        try run("testMemoryTermsModelUpdatesWithStorageWarning") {
            let blocked = temp.appendingPathComponent("model-blocked")
            try Data("not a directory".utf8).write(to: blocked)
            let session = try EngineSession(resourceDirectory: resources, userDataDirectory: blocked)
            let model = SettingsModel(engine: session)
            try expect(model.error != nil, "Persistent storage warning missing")
            model.input = "su"
            model.add()
            try expect(model.terms == ["su"] && model.input.isEmpty, "Successful memory addition was hidden")
            try expect(model.error != nil, "Storage warning disappeared")
            model.remove("su")
            try expect(model.terms.isEmpty && model.error != nil, "Memory removal did not update list")
            model.input = "two words"
            model.add()
            try expect(model.input == "two words" && model.terms.isEmpty, "Invalid operation was treated as success")
        }
        try runSettingsSnippetChecks(resources: resources, temporaryDirectory: temp, run: run)
        try runPersonalizationChecks(resources: resources, temporaryDirectory: temp, run: run)
        if let url = ProcessInfo.processInfo.environment["EASYSMARTINPUT_MODEL_DOWNLOAD_TEST_URL"].flatMap(URL.init(string:)) {
            let directory = temp.appendingPathComponent("downloaded-model")
            let manager = LocalAIModelManager(directory: directory, source: url)
            func waitForDownload() async throws {
                let deadline = Date().addingTimeInterval(180)
                var sawProgress = false
                while Date() < deadline {
                    switch manager.status {
                    case .installed:
                        try expect(sawProgress, "Download never reported progress")
                        try expect(LocalAIModelStorage.isInstalled(at: directory), "Verified model is missing")
                        return
                    case .downloading(let progress):
                        if progress > 0 { sawProgress = true }
                    case .failed(let error):
                        throw EasySmartInputError.engine(error)
                    default: break
                    }
                    try await Task.sleep(nanoseconds: 50_000_000)
                }
                throw EasySmartInputError.engine("Model download timed out")
            }
            try expect(manager.status == .notInstalled, "Model installed before enable")
            manager.setEnabled(true)
            try expect(manager.status.isBusy, "First enable did not initiate download")
            try await waitForDownload()
            manager.setEnabled(false)
            try expect(manager.status == .installed, "Disabling removed model")
            manager.setEnabled(true)
            try expect(manager.status == .installed, "Existing model was downloaded again")
            manager.removeModel()
            try expect(manager.status == .notInstalled && !FileManager.default.fileExists(atPath: directory.path),
                       "Removing model left weights behind")
            manager.setEnabled(true)
            try expect(manager.status.isBusy, "Re-enable after removal did not initiate download")
            try await waitForDownload()
            manager.removeModel()
            manager.setEnabled(true)
            manager.setEnabled(false)
            try await Task.sleep(nanoseconds: 200_000_000)
            try expect(manager.status == .notInstalled && !LocalAIModelStorage.isInstalled(at: directory),
                       "Cancelled download installed a model")
            passed += 1
            print("PASS testModelDownloadRemoveAndRedownload")
        }
        if ProcessInfo.processInfo.environment["EASYSMARTINPUT_UPDATE_LIVE_CHECK"] == "1" {
            let old = try AppReleaseVersion(version: "0.4.11", build: 38)
            let service = GitHubUpdateService()
            guard case .available(let update) = try await service.check(current: old) else {
                throw CheckFailure.failed("No published update found")
            }
            try expect(update.downloadURL.host == "github.com", "Unexpected download host")
            try expect(update.releaseURL.host == "github.com", "Unexpected release host")
            passed += 1
            print("PASS live update detection and release link (v" + update.release.version + ")")
        }
        print("Swift checks: \(passed) passed")
    }
}
