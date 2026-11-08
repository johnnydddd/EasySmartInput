import AppKit
import Carbon
import InputMethodKit
import QuickInputBridge
import os

@MainActor
final class NativeTextClient: TextClient {
    private weak var object: AnyObject?
    init(_ client: AnyObject) { object = client }
    private var input: (any IMKTextInput)? { object as? any IMKTextInput }
    var isValid: Bool { input != nil }
    func insertText(_ text: String) {
        input?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    func setMarkedText(_ text: String, selection: NSRange) {
        input?.setMarkedText(text, selectionRange: selection, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    func caretRect() -> NSRect {
        var rect = NSRect.zero
        _ = input?.attributes(forCharacterIndex: 0, lineHeightRectangle: &rect)
        return rect
    }
}

@objc(QuickInputController)
final class InputController: IMKInputController {
    var coordinator: SessionCoordinator?
    var nativeClient: NativeTextClient?
    private let logger = Logger(subsystem: "dev.quickinput.inputmethod", category: "InputMethod")

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        MainActor.assumeIsolated {
            guard let inputClient = inputClient as AnyObject?,
                  inputClient is any IMKTextInput,
                  let resources = Bundle.main.resourceURL else { return }
            let data = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
                .appendingPathComponent("QuickInput")
            do {
                let native = NativeTextClient(inputClient)
                let session = try EngineSession(resourceDirectory: resources, userDataDirectory: data)
                nativeClient = native
                coordinator = SessionCoordinator(engine: session, client: native)
            } catch {
                logger.error("Input engine initialization failed. Check bundled dictionary resources.")
            }
        }
    }
    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        MainActor.assumeIsolated {
            guard let event, event.type == .keyDown, let coordinator else { return false }
            if IsSecureEventInputEnabled() {
                coordinator.cancel()
                return false
            }
            let key: InputKey
            switch event.keyCode {
            case 36, 76: key = .enter
            case 48: key = .tab
            case 49: key = .space
            case 51: key = .backspace
            case 53: key = .escape
            case 123: key = .left
            case 124: key = .right
            case 125: key = .down
            case 126: key = .up
            default: key = .character
            }
            let flags = event.modifierFlags
            return coordinator.handle(.key(key, text: event.characters ?? "",
                modifiers: .init(shift: flags.contains(.shift), command: flags.contains(.command),
                                 control: flags.contains(.control), option: flags.contains(.option))))
        }
    }
    override func activateServer(_ sender: Any!) {
        MainActor.assumeIsolated { coordinator?.activate() }
    }
    override func commitComposition(_ sender: Any!) {
        MainActor.assumeIsolated { coordinator?.commitComposition() }
    }
    override func deactivateServer(_ sender: Any!) {
        MainActor.assumeIsolated { coordinator?.deactivate() }
    }
}
