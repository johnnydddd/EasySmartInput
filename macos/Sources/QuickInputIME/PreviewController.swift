import AppKit
import QuickInputBridge

@MainActor
private final class PreviewTextView: NSTextView, TextClient {
    weak var coordinator: SessionCoordinator?
    var isValid: Bool { window != nil }
    func insertText(_ text: String) {
        super.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    func setMarkedText(_ text: String, selection: NSRange) {
        super.setMarkedText(styledMarkedText(text, selection: selection), selectedRange: selection, replacementRange: NSRange(location: NSNotFound, length: 0))
    }
    override func keyDown(with event: NSEvent) {
        if coordinator?.handle(event) == true { return }
        super.keyDown(with: event)
    }
    override func flagsChanged(with event: NSEvent) {
        if coordinator?.handle(event) == true { return }
        super.flagsChanged(with: event)
    }
    override func mouseDown(with event: NSEvent) {
        _ = coordinator?.handle(event)
        super.mouseDown(with: event)
    }
}

/// Development preview uses a real NSTextView and the real Rust core.
/// It does not register or select a system input source.
@MainActor
final class PreviewController: NSObject, NSWindowDelegate {
    private let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 720, height: 430),
        styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
    private let textView = PreviewTextView()
    private let panels = CompositionPanels()
    private var settings: SettingsController?
    private var coordinator: SessionCoordinator?
    private var windowLifecycle: WindowSessionLifecycle?
    private let modeButton = NSButton(title: "中／英：混打", target: nil, action: nil)

    func show() throws {
        configureMenus()
        let override = ProcessInfo.processInfo.environment["EASYSMARTINPUT_RESOURCES"]
            ?? ProcessInfo.processInfo.environment["QUICKINPUT_RESOURCES"]
        guard let resources = override.map({ URL(fileURLWithPath: $0) }) ?? Bundle.main.resourceURL else {
            throw QuickInputError.engine("Missing preview resources")
        }
        // Preserve the separate development profile across the product rename.
        let data = FileManager.default.temporaryDirectory.appendingPathComponent("QuickInputPreview")
        settings = SettingsController(resourceDirectory: resources, userDataDirectory: data)
        let engine = try EngineSession(resourceDirectory: resources, userDataDirectory: data)
        let coordinator = SessionCoordinator(engine: engine, client: textView)
        coordinator.canUseLocalAI = { true }
        self.coordinator = coordinator
        windowLifecycle = WindowSessionLifecycle(window: window, coordinator: coordinator)
        textView.coordinator = coordinator
        panels.onSelectCandidate = { [weak coordinator] index in _ = coordinator?.handle(.selectCandidate(index)) }
        panels.onConfirmSnippet = { [weak coordinator] trigger in _ = coordinator?.handle(.confirmSnippet(trigger)) }
        panels.onHighlightCandidate = { [weak coordinator] index in _ = coordinator?.handle(.highlightCandidate(index)) }
        panels.onPinCandidate = { [weak coordinator] pin, pinned in _ = coordinator?.handle(.setPinnedCandidate(pin, pinned: pinned)) }
        coordinator.onSessionEnd = { [weak self] in self?.panels.hide() }
        coordinator.onOpenSettings = { [weak self] in self?.showSettings() }
        coordinator.onModeStatusChange = { [weak self] mode, preferences in
            guard let self else { return }
            let screen = self.window.screen ?? NSScreen.main
            guard let screen else { return }
            self.panels.showStatus(mode: mode, preferences: preferences, visibleFrame: screen.visibleFrame)
        }
        coordinator.onPresentationChange = { [weak self] response in
            guard let self else { return }
            self.modeButton.title = response.inputMode == .english ? "中／英：英文" : "中／英：混打"
            if response.preferences?.aiCandidateRankingEnabled == true, response.inputMode == .mixed,
               !response.preedit.isEmpty, !response.candidatesVisible,
               response.snippetSuggestion == nil, response.commitText == nil,
               let coordinator = self.coordinator, let screen = self.window.screen ?? NSScreen.main {
                let caret = self.textView.firstRect(forCharacterRange: self.textView.selectedRange(), actualRange: nil)
                let screens = NSScreen.screens.map(\.frame)
                if let anchor = TextAnchorResolver.resolve([caret], screens: screens, window: self.window.frame,
                                                            primaryScreenTop: screens.first?.maxY ?? 0) {
                    self.panels.showAIStatus(coordinator.aiStatusText, anchor: anchor, visibleFrame: screen.visibleFrame)
                    if let notice = response.aiSelectionNotice {
                        let marked = self.textView.markedRange()
                        var target = anchor
                        if marked.location != NSNotFound, notice.range.location <= marked.length,
                           notice.range.length <= marked.length - notice.range.location {
                            let range = NSRange(location: marked.location + notice.range.location, length: notice.range.length)
                            let rect = self.textView.firstRect(forCharacterRange: range, actualRange: nil)
                            if let valid = TextAnchorResolver.resolve([rect], screens: screens, window: self.window.frame,
                                                                       primaryScreenTop: screens.first?.maxY ?? 0) {
                                target = valid
                            }
                        }
                        self.panels.showAISelection(notice, anchor: target, visibleFrame: screen.visibleFrame,
                            isTail: NSMaxRange(notice.range) == response.preedit.utf16.count)
                    }
                } else {
                    self.panels.hideAIStatus()
                }
            }
            guard response.candidatesVisible || response.snippetSuggestion != nil else {
                self.panels.update(response, caretRect: .zero, visibleFrame: .zero); return
            }
            let caret = self.textView.firstRect(forCharacterRange: self.textView.selectedRange(), actualRange: nil)
            guard let screen = NSScreen.screens.first(where: { $0.frame.intersects(caret) }) ?? NSScreen.main else { return }
            self.panels.update(response, caretRect: caret, visibleFrame: screen.visibleFrame)
        }
        window.title = "EasySmartInput 本機測試"
        window.isReleasedWhenClosed = false
        window.delegate = self
        let content = NSView()
        let title = NSTextField(labelWithString: "注音與英文，連續輸入")
        title.font = .systemFont(ofSize: 24, weight: .semibold)
        let subtitle = NSTextField(labelWithString: "英文半形・保留大小寫・不補全")
        subtitle.textColor = .secondaryLabelColor
        let hint = NSTextField(wrappingLabelWithString: "中／英鍵或按鈕切換混打／全英文。Shift 輸入大寫。向下鍵開啟候選、Enter 確認、Esc 返回。此視窗不會切換系統輸入法。")
        hint.font = .systemFont(ofSize: 12)
        hint.textColor = .secondaryLabelColor
        let button = NSButton(title: "設定…", target: self, action: #selector(showSettings))
        modeButton.target = self
        modeButton.action = #selector(toggleInputMode)
        modeButton.refusesFirstResponder = true
        modeButton.toolTip = "切換中英混打與全英文輸入"
        let scroll = NSScrollView()
        scroll.borderType = .bezelBorder
        scroll.hasVerticalScroller = true
        scroll.documentView = textView
        textView.isRichText = false
        textView.allowsUndo = true
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = false
        textView.font = .systemFont(ofSize: 22)
        textView.textContainerInset = NSSize(width: 16, height: 16)
        textView.minSize = NSSize(width: 0, height: 240)
        textView.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]
        textView.textContainer?.widthTracksTextView = true
        for view in [title, subtitle, scroll, hint, modeButton, button] {
            view.translatesAutoresizingMaskIntoConstraints = false
            content.addSubview(view)
        }
        NSLayoutConstraint.activate([
            title.topAnchor.constraint(equalTo: content.topAnchor, constant: 26),
            title.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 28),
            subtitle.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 8),
            subtitle.leadingAnchor.constraint(equalTo: title.leadingAnchor),
            button.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -28),
            button.centerYAnchor.constraint(equalTo: title.centerYAnchor),
            modeButton.trailingAnchor.constraint(equalTo: button.leadingAnchor, constant: -12),
            modeButton.centerYAnchor.constraint(equalTo: button.centerYAnchor),
            scroll.topAnchor.constraint(equalTo: subtitle.bottomAnchor, constant: 22),
            scroll.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 28),
            scroll.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -28),
            scroll.bottomAnchor.constraint(equalTo: hint.topAnchor, constant: -14),
            hint.leadingAnchor.constraint(equalTo: scroll.leadingAnchor),
            hint.trailingAnchor.constraint(equalTo: scroll.trailingAnchor),
            hint.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -22)
        ])
        window.contentView = content
        window.center()
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(textView)
        if #available(macOS 14.0, *) { NSApp.activate() } else { NSApp.activate(ignoringOtherApps: true) }
    }
    @objc private func toggleInputMode() {
        _ = coordinator?.handle(.toggleInputMode)
        window.makeFirstResponder(textView)
    }
    @objc private func showSettings() {
        coordinator?.commitComposition()
        panels.hide()
        settings?.show()
    }
    private func configureMenus() {
        let menu = NSMenu()
        let applicationItem = NSMenuItem()
        let applicationMenu = NSMenu(title: "EasySmartInput Preview")
        applicationMenu.addItem(withTitle: "結束 EasySmartInput 測試", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        applicationItem.submenu = applicationMenu
        menu.addItem(applicationItem)
        let editItem = NSMenuItem()
        let edit = NSMenu(title: "編輯")
        edit.addItem(withTitle: "復原", action: NSSelectorFromString("undo:"), keyEquivalent: "z")
        let redo = edit.addItem(withTitle: "重做", action: NSSelectorFromString("redo:"), keyEquivalent: "z")
        redo.keyEquivalentModifierMask = [.command, .shift]
        edit.addItem(.separator())
        edit.addItem(withTitle: "剪下", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "拷貝", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "貼上", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "全選", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        editItem.submenu = edit
        menu.addItem(editItem)
        NSApp.mainMenu = menu
    }
    func windowWillClose(_ notification: Notification) { NSApp.terminate(nil) }
}
