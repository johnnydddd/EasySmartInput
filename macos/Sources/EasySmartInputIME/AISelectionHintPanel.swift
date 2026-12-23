import AppKit
import EasySmartInputBridge

/// Non-interactive status badge while composing. A completed AI decision
/// temporarily replaces the badge with the specific word annotation.
@MainActor
final class AISelectionHintPanel {
    private let panel = NonactivatingPanel(contentRect: .zero,
        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let label = NSTextField(labelWithString: "")
    private let indicator = NSView()
    private var notice: AiSelectionNotice?
    private var noticeIsTail = false
    private var status: (text: String, anchor: NSRect, screen: NSRect)?
    private var hideWork: DispatchWorkItem?
    private var generation = 0

    init() {
        panel.level = .floating
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = true
        let content = NSVisualEffectView()
        content.material = .popover
        content.state = .active
        content.wantsLayer = true
        content.layer?.cornerRadius = 7
        content.layer?.masksToBounds = true
        label.font = .systemFont(ofSize: 11, weight: .semibold)
        label.textColor = .labelColor
        label.alignment = .left
        indicator.wantsLayer = true
        indicator.layer?.cornerRadius = 3
        content.addSubview(indicator)
        content.addSubview(label)
        panel.contentView = content
    }

    func updateStatus(_ text: String, anchor: NSRect, screen: NSRect) {
        status = (text, anchor, screen)
        if notice == nil { render(text, anchor: anchor, screen: screen, color: .systemGreen) }
    }

    func show(_ notice: AiSelectionNotice, anchor: NSRect, screen: NSRect, isTail: Bool) {
        // An earlier-position confirmation must not immediately obscure the
        // just-checked final word. A real replacement still takes precedence.
        if self.notice != nil, noticeIsTail, !isTail, notice.kind != .selected { return }
        guard screen.width > 20, screen.height > 30 else { return }
        hideWork?.cancel()
        generation &+= 1
        let token = generation
        self.notice = notice
        noticeIsTail = isTail
        let text: String
        switch notice.kind {
        case .selected: text = "AI 選字 · " + notice.text
        case .confirmed: text = "AI 確認 · " + notice.text
        case .retained: text = "AI 保留 · " + notice.text
        }
        render(text, anchor: anchor, screen: screen,
               color: notice.kind == .retained ? .systemOrange : .systemGreen)
        let work = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                if self?.generation == token { self?.finishNotice() }
            }
        }
        hideWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: work)
    }

    private func render(_ text: String, anchor: NSRect, screen: NSRect, color: NSColor) {
        guard screen.width > 20, screen.height > 30 else { panel.orderOut(nil); return }
        label.stringValue = text
        label.setAccessibilityLabel(text)
        indicator.layer?.backgroundColor = color.cgColor
        let size = NSSize(width: max(65, label.intrinsicContentSize.width + 30), height: 25)
        let frame = CandidateLayout.aiHintFrame(anchor: anchor, screen: screen, size: size)
        if panel.frame != frame { panel.setFrame(frame, display: true) }
        indicator.frame = NSRect(x: 9, y: 9, width: 7, height: 7)
        label.frame = NSRect(x: 21, y: 5, width: max(0, frame.width - 27), height: 15)
        if !panel.isVisible { panel.orderFrontRegardless() }
    }

    func retainIfValid(_ response: EngineResponse) {
        guard response.preferences?.aiCandidateRankingEnabled == true,
              response.inputMode == .mixed, !response.preedit.isEmpty,
              !response.candidatesVisible, response.snippetSuggestion == nil,
              response.commitText == nil else { hide(); return }
        if let notice, !notice.matches(response.preedit) { finishNotice() }
    }

    private func finishNotice() {
        generation &+= 1
        hideWork?.cancel()
        hideWork = nil
        notice = nil
        noticeIsTail = false
        if let status { render(status.text, anchor: status.anchor, screen: status.screen, color: .systemGreen) }
        else { panel.orderOut(nil) }
    }

    func hide() {
        status = nil
        finishNotice()
    }

    deinit { hideWork?.cancel() }
}
