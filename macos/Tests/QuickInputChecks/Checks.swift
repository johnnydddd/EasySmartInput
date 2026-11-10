import Foundation
import AppKit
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
    func insertText(_ text: String) { inserted.append(text); marked = "" }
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
            if let filter = ProcessInfo.processInfo.environment["QUICKINPUT_CHECK_FILTER"], !name.contains(filter) { return }
            try body(); passed += 1; print("PASS " + name)
        }

        try run("testRealRustRoundTrip") {
            let e = try engine()
            for c in "Python" { _ = try e.handle(.key(.character, text: String(c))) }
            let result = try e.handle(.commit)
            try expect(result.commitText == "Python", "English was changed")
            try expect(result.preedit.isEmpty, "Composition was not cleared")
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
        print("Swift checks: \(passed) passed")
    }
}
