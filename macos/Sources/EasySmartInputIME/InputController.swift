import AppKit
import Carbon
import InputMethodKit
import EasySmartInputBridge
import os

@MainActor
struct WindowPresentations {
    enum Kind { case composition, modeStatus }

    private var composition: (() -> Void)?
    private var modeStatus: (() -> Void)?

    mutating func schedule(_ kind: Kind, _ update: @escaping () -> Void) {
        switch kind {
        case .composition: composition = update
        case .modeStatus: modeStatus = update
        }
    }

    mutating func cancelComposition() { composition = nil }

    mutating func take() -> [() -> Void] {
        let callbacks = [modeStatus, composition].compactMap { $0 }
        self = Self()
        return callbacks
    }
}

@MainActor
final class NativeTextClient: TextClient {
    private var object: AnyObject?
    private var lastTextAnchor: NSRect?
    private var lastClickAnchor: NSRect?
    private var anchorWindow: NSRect?
    private var windowLookup: Task<Void, Never>?
    private var windowPID: pid_t?
    private var windowExpiry = Date.distantPast
    private var pendingPresentations = WindowPresentations()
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
        windowLookup?.cancel()
        windowLookup = nil
        windowPID = nil
        pendingPresentations = WindowPresentations()
        windowExpiry = .distantPast
        anchorWindow = nil
    }
    func recordInputClick() {
        let point = NSEvent.mouseLocation
        resetAnchors()
        withFocusedWindow {}
        lastClickAnchor = NSRect(x: point.x, y: point.y - 9, width: 1, height: 18)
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
    func cancelPresentation() { pendingPresentations.cancelComposition() }
    func cancelPresentations() { pendingPresentations = WindowPresentations() }

    func withFocusedWindow(_ kind: WindowPresentations.Kind = .composition, _ update: @escaping () -> Void) {
        guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier,
              let primaryTop = NSScreen.screens.first?.frame.maxY else { return }
        if windowPID != pid {
            resetAnchors()
            windowPID = pid
        }
        pendingPresentations.schedule(kind, update)
        guard windowLookup == nil else { return }
        windowLookup = Task { [weak self] in
            guard let self, !Task.isCancelled else { return }
            if self.windowExpiry <= Date() {
                let frame = await Task.detached(priority: .userInitiated) {
                    Self.focusedWindow(pid: pid, primaryTop: primaryTop)
                }.value
                guard !Task.isCancelled else { return }
                if let previous = self.anchorWindow, previous != frame {
                    self.lastTextAnchor = nil
                    self.lastClickAnchor = nil
                }
                self.anchorWindow = frame
                self.windowExpiry = Date().addingTimeInterval(0.12)
            }
            self.windowLookup = nil
            let latest = self.pendingPresentations.take()
            guard self.isValid, !IsSecureEventInputEnabled(),
                  NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return }
            for update in latest { update() }
        }
    }

    private nonisolated static func focusedWindow(pid: pid_t, primaryTop: CGFloat) -> NSRect? {
        guard let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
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
        let window = anchorWindow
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
            let rect = input.firstRect(forCharacterRange: absolute, actualRange: nil).standardized
            if TextAnchorResolver.isValid(rect, screens: screens, window: window) {
                lastTextAnchor = rect
                return rect
            }
            candidates.append(rect)
        }
        // A client's selected-range rectangle or inline index zero is often
        // available when the particular candidate word's range is not.
        let selection = input.selectedRange()
        if selection.location != NSNotFound, selection.length != NSNotFound {
            let rect = input.firstRect(forCharacterRange: selection, actualRange: nil).standardized
            if TextAnchorResolver.isValid(rect, screens: screens, window: window) {
                lastTextAnchor = rect
                return rect
            }
            candidates.append(rect)
        }
        if range.location != 0 {
            var origin = NSRect.zero
            _ = input.attributes(forCharacterIndex: 0, lineHeightRectangle: &origin)
            candidates.append(origin)
        }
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


}

// Result is consumed immediately on the callback thread, including NSMenu.
private struct IMKResult<Value>: @unchecked Sendable {
    let value: Value
}

// InputMethodKit callbacks use unannotated Objective-C objects. Invoke the
// callback synchronously on the checked main executor, never in a Task.
private func onIMKMainThread<Input, Output>(_ input: Input, _ action: @MainActor (Input) -> Output) -> Output {
    nonisolated(unsafe) let local = input
    return MainActor.assumeIsolated { IMKResult(value: action(local)) }.value
}

@MainActor
@objc(EasySmartInputController)
final class InputController: IMKInputController {
    var coordinator: SessionCoordinator?
    var nativeClient: NativeTextClient?
    var panels: CompositionPanels?
    private var secureInputActive = false
    private let logger = Logger(subsystem: "dev.easysmartinput.inputmethod.EasySmartInput", category: "InputMethod")

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        onIMKMainThread((self, inputClient)) { controller, inputClient in
            guard let inputClient = inputClient as AnyObject?,
                  inputClient is any IMKTextInput,
                  let resources = Bundle.main.resourceURL else { return }
            let data = EasySmartInputDataLocation.profileDirectory
            do {
                let native = NativeTextClient(inputClient)
                let session = try EngineSession(resourceDirectory: resources, userDataDirectory: data, compact: true)
                controller.nativeClient = native
                let c = SessionCoordinator(engine: session, client: native,
                    canUseLocalAI: { [weak native] in native?.isValid == true && !IsSecureEventInputEnabled() })
                let panel = CompositionPanels()
                panel.onSelectCandidate = { [weak c] index in _ = c?.handle(.selectCandidate(index)) }
                panel.onConfirmSnippet = { [weak c] trigger in _ = c?.handle(.confirmSnippet(trigger)) }
                panel.onHighlightCandidate = { [weak c] index in _ = c?.handle(.highlightCandidate(index)) }
                panel.onPinCandidate = { [weak c] pin, pinned in
                    guard let c, c.handle(.setPinnedCandidate(pin, pinned: pinned)) else { return "候選視窗已失去焦點" }
                    return c.presentation.error
                }
                c.onSessionEnd = { [weak native] in native?.cancelPresentations(); panel.hide() }
                c.onOpenSettings = { [weak controller] in controller?.showSettings() }
                c.onModeStatusChange = { [weak native] mode, preferences in
                    guard let native, native.isValid else { panel.hide(); return }
                    native.withFocusedWindow(.modeStatus) { [weak native] in
                        let caret = native?.rectForMarkedRange(NSRange(location: 0, length: 0))
                        let screen = caret.flatMap { rect in
                            NSScreen.screens.first { $0.frame.contains(NSPoint(x: rect.midX, y: rect.midY)) }
                        } ?? NSScreen.main
                        if let screen {
                            panel.showStatus(mode: mode, preferences: preferences, visibleFrame: screen.visibleFrame)
                        }
                    }
                }
                c.onPresentationChange = { [weak native, weak c] response in
                    native?.cancelPresentation()
                    if response.shouldShowAiHint {
                        native?.withFocusedWindow { [weak native, weak c] in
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
                    native.withFocusedWindow { [weak native] in
                        guard let caret = native?.rectForMarkedRange(NSRange(location: 0, length: 0)),
                              let screen = NSScreen.screens.first(where: {
                                  $0.frame.contains(NSPoint(x: caret.midX, y: caret.midY))
                              }) else { panel.hide(); return }
                        panel.update(response, caretRect: caret, visibleFrame: screen.visibleFrame)
                    }
                }
                controller.panels = panel
                controller.coordinator = c
            } catch {
                controller.logger.error("Input engine initialization failed. Check bundled dictionary resources.")
            }
        }
    }
    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        onIMKMainThread((self, event, sender)) { controller, event, sender in
            guard let event, let coordinator = controller.coordinator else { return false }
            controller.nativeClient?.bind(sender)
            let secureInput = SecureInputNotifier.shared
            if IsSecureEventInputEnabled() {
                // Clear composition on entry. Subsequent keys belong to the
                // system and must not dismiss a warning that is already visible.
                if !controller.secureInputActive {
                    coordinator.cancel()
                    controller.secureInputActive = true
                }
                if let screen = NSScreen.main,
                   let warning = secureInput.warning(for: event,
                       frontmostPID: NSWorkspace.shared.frontmostApplication?.processIdentifier) {
                    controller.panels?.showSecureInputWarning(warning, visibleFrame: screen.visibleFrame)
                }
                return false
            }
            secureInput.reset()
            if controller.secureInputActive {
                controller.secureInputActive = false
                controller.panels?.hideSecureInputWarning()
            }
            if event.type == .leftMouseDown { controller.nativeClient?.recordInputClick() }
            return coordinator.handle(event)
        }
    }
    override func recognizedEvents(_ sender: Any!) -> Int {
        // Adding modifier events disables IMK's default mouse commit handling.
        let mask: NSEvent.EventTypeMask = [.keyDown, .flagsChanged, .leftMouseDown]
        return Int(mask.rawValue)
    }
    override func activateServer(_ sender: Any!) {
        onIMKMainThread((self, sender)) { controller, sender in
            controller.nativeClient?.bind(sender)
            controller.nativeClient?.resetAnchors()
            controller.nativeClient?.useQWERTYKeyboard()
            let clientBundle = (sender as? any IMKTextInput)?.bundleIdentifier()
            let bundleID = clientBundle.flatMap { $0.isEmpty ? nil : $0 }
                ?? NSWorkspace.shared.frontmostApplication?.bundleIdentifier
            controller.coordinator?.activate(bundleID: bundleID)
        }
    }
    override func commitComposition(_ sender: Any!) {
        onIMKMainThread((self, sender)) { controller, sender in
            controller.nativeClient?.bind(sender)
            controller.coordinator?.commitComposition()
        }
    }
    override func deactivateServer(_ sender: Any!) {
        onIMKMainThread((self, sender)) { controller, sender in
            controller.nativeClient?.bind(sender)
            controller.coordinator?.deactivate()
            controller.nativeClient?.releaseClient()
        }
    }
    override func menu() -> NSMenu! {
        onIMKMainThread(self) { controller in
            let coordinator = controller.coordinator
            let menu = NSMenu(title: "EasySmartInput")
            let statusLines = SecureInputNotifier.shared.menuLines(
                frontmostPID: NSWorkspace.shared.frontmostApplication?.processIdentifier)
            for line in statusLines {
                let item = NSMenuItem(title: line, action: nil, keyEquivalent: "")
                item.isEnabled = false
                menu.addItem(item)
            }
            if !statusLines.isEmpty { menu.addItem(.separator()) }
            let english = coordinator?.presentation.inputMode == .english
            let mode = NSMenuItem(title: english ? "切換為中英混打" : "切換為全英文輸入",
                action: #selector(toggleInputMode(_:)), keyEquivalent: "")
            mode.target = controller
            menu.addItem(mode)
            let ai = NSMenuItem(title: coordinator?.aiStatusText ?? "AI 已停用", action: nil, keyEquivalent: "")
            ai.isEnabled = false
            menu.addItem(ai)
            menu.addItem(.separator())
            let item = NSMenuItem(title: "EasySmartInput 設定…", action: #selector(showPreferences(_:)), keyEquivalent: "")
            item.target = controller
            menu.addItem(item)
            let update = NSMenuItem(title: UpdateManager.shared.menuTitle,
                action: #selector(showUpdates(_:)), keyEquivalent: "")
            update.target = controller
            menu.addItem(update)
            return menu
        }
    }
    @objc private func showUpdates(_ sender: Any?) {
        coordinator?.commitComposition()
        panels?.hide()
        SettingsController.shared.show(initialSection: .about)
        UpdateManager.shared.check(manual: true)
    }
    @objc private func toggleInputMode(_ sender: Any?) {
        _ = coordinator?.handle(.toggleInputMode)
    }
    override func showPreferences(_ sender: Any!) {
        onIMKMainThread(self) { $0.showSettings() }
    }
    @MainActor
    private func showSettings() {
        coordinator?.commitComposition()
        panels?.hide()
        SettingsController.shared.show()
    }
}
