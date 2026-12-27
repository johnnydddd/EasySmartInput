import AppKit
import Carbon
import InputMethodKit
import EasySmartInputBridge
import os

@MainActor
final class NativeTextClient: TextClient {
    private var object: AnyObject?
    private var lastTextAnchor: NSRect?
    private var lastClickAnchor: NSRect?
    private var anchorWindow: NSRect?
    init(_ client: AnyObject) { object = client }
    private var input: (any IMKTextInput)? { object as? any IMKTextInput }
    var isValid: Bool { input != nil }
    // IMK supplies transient client proxies through its callbacks.
    func bind(_ sender: Any?) {
        if let sender = sender as AnyObject?, sender is any IMKTextInput {
            object = sender
        }
    }
    func releaseClient() {
        object = nil
        resetAnchors()
    }
    func resetAnchors() {
        lastTextAnchor = nil
        lastClickAnchor = nil
        anchorWindow = nil
    }
    func recordInputClick() {
        let point = NSEvent.mouseLocation
        lastTextAnchor = nil
        lastClickAnchor = NSRect(x: point.x, y: point.y - 9, width: 1, height: 18)
        anchorWindow = focusedWindow()
    }
    func useQWERTYKeyboard() {
        input?.overrideKeyboard(withKeyboardNamed: "com.apple.keylayout.ABC")
    }
    func insertText(_ text: String) {
        input?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    func setMarkedText(_ text: String, selection: NSRange) {
        if text.isEmpty { lastTextAnchor = nil }
        input?.setMarkedText(styledMarkedText(text, selection: selection), selectionRange: markedCaretRange(text, selection: selection), replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    private func focusedWindow() -> NSRect? {
        guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier,
              let primaryTop = NSScreen.screens.first?.frame.maxY,
              let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                       kCGNullWindowID) as? [[String: Any]] else { return nil }
        for window in windows {
            guard (window[kCGWindowOwnerPID as String] as? Int32) == pid,
                  (window[kCGWindowLayer as String] as? Int) == 0,
                  let bounds = window[kCGWindowBounds as String] as? NSDictionary,
                  let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary),
                  rect.width >= 80, rect.height >= 40 else { continue }
            return NSRect(x: rect.minX, y: primaryTop - rect.maxY, width: rect.width, height: rect.height)
        }
        return nil
    }

    func rectForMarkedRange(_ range: NSRange) -> NSRect? {
        guard let input else { return nil }
        let screens = NSScreen.screens.map(\.frame)
        let window = focusedWindow()
        if anchorWindow != window {
            lastTextAnchor = nil
            lastClickAnchor = nil
            anchorWindow = window
        }
        var candidates: [NSRect] = []
        // IMK documents this index as relative to the inline composition.
        // Prefer this candidate-window positioning API to document offsets.
        var relative = NSRect.zero
        _ = input.attributes(forCharacterIndex: range.location, lineHeightRectangle: &relative)
        if TextAnchorResolver.isValid(relative.standardized, screens: screens, window: window) {
            lastTextAnchor = relative.standardized
            return relative.standardized
        }
        candidates.append(relative)
        let marked = input.markedRange()
        if marked.location != NSNotFound, marked.length != NSNotFound,
           range.location <= marked.length, range.length <= marked.length - range.location,
           marked.location <= Int.max - range.location {
            let absolute = NSRange(location: marked.location + range.location, length: range.length)
            candidates.append(input.firstRect(forCharacterRange: absolute, actualRange: nil))
        }
        // A client's selected-range rectangle or inline index zero is often
        // available when the particular candidate word's range is not.
        let selection = input.selectedRange()
        if selection.location != NSNotFound, selection.length != NSNotFound {
            candidates.append(input.firstRect(forCharacterRange: selection, actualRange: nil))
        }
        var origin = NSRect.zero
        _ = input.attributes(forCharacterIndex: 0, lineHeightRectangle: &origin)
        candidates.append(origin)
        if let valid = TextAnchorResolver.resolve(candidates, screens: screens, window: window,
                                                   primaryScreenTop: screens.first?.maxY ?? 0) {
            lastTextAnchor = valid
            return valid
        }
        // Never synthesize a position at a desktop edge. Retain only a
        // validated caret, or the point where this input session was clicked.
        for fallback in [lastTextAnchor, lastClickAnchor].compactMap({ $0 }) {
            if TextAnchorResolver.isValid(fallback, screens: screens, window: window) { return fallback }
        }
        return nil
    }

    func caretRect() -> NSRect {
        rectForMarkedRange(NSRange(location: 0, length: 0)) ?? .zero
    }

}

@objc(EasySmartInputController)
final class InputController: IMKInputController {
    var coordinator: SessionCoordinator?
    var nativeClient: NativeTextClient?
    var panels: CompositionPanels?
    private let logger = Logger(subsystem: "dev.easysmartinput.inputmethod.EasySmartInput", category: "InputMethod")

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        MainActor.assumeIsolated {
            guard let inputClient = inputClient as AnyObject?,
                  inputClient is any IMKTextInput,
                  let resources = Bundle.main.resourceURL else { return }
            let data = EasySmartInputDataLocation.profileDirectory
            do {
                let native = NativeTextClient(inputClient)
                let session = try EngineSession(resourceDirectory: resources, userDataDirectory: data)
                nativeClient = native
                let c = SessionCoordinator(engine: session, client: native)
                c.canUseLocalAI = { [weak native] in native?.isValid == true && !IsSecureEventInputEnabled() }
                let panel = CompositionPanels()
                panel.onSelectCandidate = { [weak c] index in _ = c?.handle(.selectCandidate(index)) }
                panel.onConfirmSnippet = { [weak c] trigger in _ = c?.handle(.confirmSnippet(trigger)) }
                panel.onHighlightCandidate = { [weak c] index in _ = c?.handle(.highlightCandidate(index)) }
                panel.onPinCandidate = { [weak c] pin, pinned in
                    guard let c, c.handle(.setPinnedCandidate(pin, pinned: pinned)) else { return "候選視窗已失去焦點" }
                    return c.presentation.error
                }
                c.onSessionEnd = { panel.hide() }
                c.onOpenSettings = { [weak self] in self?.showSettings() }
                c.onModeStatusChange = { [weak native] mode, preferences in
                    guard let native, native.isValid else { panel.hide(); return }
                    let caret = native.caretRect()
                    guard let screen = NSScreen.screens.first(where: { $0.frame.intersects(caret) }) ?? NSScreen.main else { return }
                    panel.showStatus(mode: mode, preferences: preferences, visibleFrame: screen.visibleFrame)
                }
                c.onPresentationChange = { [weak native, weak c] response in
                    if response.shouldShowAiHint {
                        panel.scheduleAIHintUpdate { [weak native, weak c] panel in
                            let caretRange = NSRange(location: response.selectionUtf16.location, length: 0)
                            guard let native, native.isValid, let c, !IsSecureEventInputEnabled(),
                                  let anchor = native.rectForMarkedRange(caretRange),
                                  let screen = NSScreen.screens.first(where: {
                                      $0.frame.contains(NSPoint(x: anchor.midX, y: anchor.midY))
                                  }) else {
                                panel.hideAIStatus()
                                return
                            }
                            panel.showAIStatus(c.aiStatusText, anchor: anchor, visibleFrame: screen.visibleFrame)
                            if let notice = response.aiSelectionNotice {
                                let word = native.rectForMarkedRange(notice.range) ?? anchor
                                let targetScreen = NSScreen.screens.first(where: {
                                    $0.frame.contains(NSPoint(x: word.midX, y: word.midY))
                                }) ?? screen
                                panel.showAISelection(notice, anchor: word, visibleFrame: targetScreen.visibleFrame,
                                    isTail: NSMaxRange(notice.range) == response.preedit.utf16.count)
                            }
                        }
                    } else {
                        panel.hideAIStatus()
                    }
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
                coordinator = c
            } catch {
                logger.error("Input engine initialization failed. Check bundled dictionary resources.")
            }
        }
    }
    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        MainActor.assumeIsolated {
            guard let event, let coordinator else { return false }
            nativeClient?.bind(sender)
            if event.type == .leftMouseDown { nativeClient?.recordInputClick() }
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
        MainActor.assumeIsolated {
            nativeClient?.bind(sender)
            nativeClient?.resetAnchors()
            nativeClient?.useQWERTYKeyboard()
            coordinator?.activate()
        }
    }
    override func commitComposition(_ sender: Any!) {
        MainActor.assumeIsolated {
            nativeClient?.bind(sender)
            coordinator?.commitComposition()
        }
    }
    override func deactivateServer(_ sender: Any!) {
        MainActor.assumeIsolated {
            nativeClient?.bind(sender)
            coordinator?.deactivate()
            nativeClient?.releaseClient()
        }
    }
    override func menu() -> NSMenu! {
        var result: NSMenu!
        MainActor.assumeIsolated {
            let menu = NSMenu(title: "EasySmartInput")
            let english = coordinator?.presentation.inputMode == .english
            let mode = NSMenuItem(title: english ? "切換為中英混打" : "切換為全英文輸入",
                action: #selector(toggleInputMode(_:)), keyEquivalent: "")
            mode.target = self
            menu.addItem(mode)
            let ai = NSMenuItem(title: coordinator?.aiStatusText ?? "AI 已停用", action: nil, keyEquivalent: "")
            ai.isEnabled = false
            menu.addItem(ai)
            menu.addItem(.separator())
            let item = NSMenuItem(title: "EasySmartInput 設定…", action: #selector(showPreferences(_:)), keyEquivalent: "")
            item.target = self
            menu.addItem(item)
            let update = NSMenuItem(title: UpdateManager.shared.menuTitle,
                action: #selector(showUpdates(_:)), keyEquivalent: "")
            update.target = self
            menu.addItem(update)
            result = menu
        }
        return result
    }
    @objc private func showUpdates(_ sender: Any?) {
        MainActor.assumeIsolated {
            coordinator?.commitComposition()
            panels?.hide()
            SettingsController.shared.show(initialSection: .about)
            UpdateManager.shared.check(manual: true)
        }
    }
    @objc private func toggleInputMode(_ sender: Any?) {
        MainActor.assumeIsolated { _ = coordinator?.handle(.toggleInputMode) }
    }
    override func showPreferences(_ sender: Any!) {
        MainActor.assumeIsolated { showSettings() }
    }
    @MainActor
    private func showSettings() {
        coordinator?.commitComposition()
        panels?.hide()
        SettingsController.shared.show()
    }
}
