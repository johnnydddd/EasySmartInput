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
    func useQWERTYKeyboard() {
        input?.overrideKeyboard(withKeyboardNamed: "com.apple.keylayout.ABC")
    }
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

@objc(EasySmartInputController)
final class InputController: IMKInputController {
    var coordinator: SessionCoordinator?
    var nativeClient: NativeTextClient?
    var panels: CompositionPanels?
    var settingsController: SettingsController?
    private let logger = Logger(subsystem: "dev.easysmartinput.inputmethod.EasySmartInput", category: "InputMethod")

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        MainActor.assumeIsolated {
            guard let inputClient = inputClient as AnyObject?,
                  inputClient is any IMKTextInput,
                  let resources = Bundle.main.resourceURL else { return }
            // Keep the existing profile location across the EasySmartInput rename.
            let data = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
                .appendingPathComponent("QuickInput")
            do {
                let native = NativeTextClient(inputClient)
                let session = try EngineSession(resourceDirectory: resources, userDataDirectory: data)
                nativeClient = native
                let c = SessionCoordinator(engine: session, client: native)
                let panel = CompositionPanels()
                panel.onSelectCandidate = { [weak c] index in _ = c?.handle(.selectCandidate(index)) }
                panel.onConfirmSnippet = { [weak c] trigger in _ = c?.handle(.confirmSnippet(trigger)) }
                panel.onHighlightCandidate = { [weak c] index in _ = c?.handle(.highlightCandidate(index)) }
                panel.onPinCandidate = { [weak c] pin, pinned in _ = c?.handle(.setPinnedCandidate(pin, pinned: pinned)) }
                c.onSessionEnd = { panel.hide() }
                c.onOpenSettings = { [weak self] in self?.showSettings() }
                c.onModeStatusChange = { [weak native] mode, preferences in
                    guard let native, native.isValid else { panel.hide(); return }
                    let caret = native.caretRect()
                    guard let screen = NSScreen.screens.first(where: { $0.frame.intersects(caret) }) ?? NSScreen.main else { return }
                    panel.showStatus(mode: mode, preferences: preferences, visibleFrame: screen.visibleFrame)
                }
                c.onPresentationChange = { [weak native] response in
                    guard response.candidatesVisible || response.snippetSuggestion != nil else {
                        panel.update(response, caretRect: .zero, visibleFrame: .zero); return
                    }
                    guard let native, native.isValid else { panel.hide(); return }
                    let caret = native.caretRect()
                    let screen = NSScreen.screens.first { $0.frame.intersects(caret) } ?? NSScreen.main
                    guard let screen else { panel.hide(); return }
                    panel.update(response, caretRect: caret, visibleFrame: screen.visibleFrame)
                }
                panels = panel
                settingsController = SettingsController()
                coordinator = c
            } catch {
                logger.error("Input engine initialization failed. Check bundled dictionary resources.")
            }
        }
    }
    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        MainActor.assumeIsolated {
            guard let event, let coordinator else { return false }
            if IsSecureEventInputEnabled() {
                coordinator.cancel()
                return false
            }
            return coordinator.handle(event)
        }
    }
    override func recognizedEvents(_ sender: Any!) -> Int {
        // Adding modifier events disables IMK's default mouse commit handling.
        let mask: NSEvent.EventTypeMask = [.keyDown, .flagsChanged, .leftMouseDown]
        return Int(mask.rawValue)
    }
    override func activateServer(_ sender: Any!) {
        MainActor.assumeIsolated { nativeClient?.useQWERTYKeyboard(); coordinator?.activate() }
    }
    override func commitComposition(_ sender: Any!) {
        MainActor.assumeIsolated { coordinator?.commitComposition() }
    }
    override func deactivateServer(_ sender: Any!) {
        MainActor.assumeIsolated { coordinator?.deactivate() }
    }
    override func menu() -> NSMenu! {
        var result: NSMenu!
        MainActor.assumeIsolated {
            let menu = NSMenu(title: "EasySmartInput")
            let english = coordinator?.presentation.inputMode == .english
            let mode = NSMenuItem(title: english ? "切換為中英混打" : "切換為全英文輸入",
                action: #selector(toggleInputMode), keyEquivalent: "")
            mode.target = self
            menu.addItem(mode)
            menu.addItem(.separator())
            let item = NSMenuItem(title: "EasySmartInput 設定…", action: #selector(showSettings), keyEquivalent: "")
            item.target = self
            menu.addItem(item)
            result = menu
        }
        return result
    }
    @objc private func toggleInputMode() {
        MainActor.assumeIsolated { _ = coordinator?.handle(.toggleInputMode) }
    }
    @objc private func showSettings() {
        MainActor.assumeIsolated {
            coordinator?.commitComposition()
            panels?.hide()
            settingsController?.show()
        }
    }
}
