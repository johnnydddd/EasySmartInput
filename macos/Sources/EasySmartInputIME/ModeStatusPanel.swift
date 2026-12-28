import AppKit
import EasySmartInputBridge

@MainActor
final class ModeStatusPanel {
    private let panel = NonactivatingPanel(contentRect: .zero,
        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let label = NSTextField(labelWithString: "")
    private let detail = NSTextField(labelWithString: "")
    private var hideWork: DispatchWorkItem?
    private var generation = 0
    private var showingWarning = false

    init() {
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = true
        let content = NSVisualEffectView()
        content.material = .popover
        content.state = .active
        content.wantsLayer = true
        content.layer?.cornerRadius = 12
        content.layer?.masksToBounds = true
        label.font = .systemFont(ofSize: 16, weight: .semibold)
        label.lineBreakMode = .byTruncatingTail
        detail.font = .systemFont(ofSize: 13)
        detail.textColor = .secondaryLabelColor
        detail.lineBreakMode = .byTruncatingTail
        content.addSubview(label)
        content.addSubview(detail)
        panel.contentView = content
    }
    func show(mode: InputMode, preferences: InputPreferences, visibleFrame: NSRect) {
        guard !showingWarning else { return }
        guard preferences.showModeHint else { hide(); return }
        let half = mode == .english || preferences.punctuationWidth == .half
        let width = half ? "・半形" : (preferences.punctuationWidth == .smart ? "・智慧標點" : "・全形")
        let text = (mode == .english ? "英文" : "中英混打") + width + (mode == .mixed && preferences.aiCandidateRankingEnabled ? "・AI" : "")
        present(text, visibleFrame: visibleFrame, durationMs: preferences.modeHintDurationMs)
    }
    func showWarning(_ text: String, visibleFrame: NSRect, durationMs: Int) {
        present(text, detailText: SecureInputNotifier.guidance, visibleFrame: visibleFrame, durationMs: durationMs)
    }
    func hideWarning() {
        if showingWarning { hide() }
    }
    func hideModeHint() {
        if !showingWarning { hide() }
    }
    private func present(_ text: String, detailText: String? = nil, visibleFrame: NSRect, durationMs: Int) {
        let height: CGFloat = detailText == nil ? 44 : 68
        guard visibleFrame.width > 36, visibleFrame.height > height + 16 else { hide(); return }
        hideWork?.cancel()
        generation &+= 1
        let token = generation
        showingWarning = detailText != nil
        label.stringValue = text
        detail.stringValue = detailText ?? ""
        detail.isHidden = !showingWarning
        let contentWidth = max(label.intrinsicContentSize.width,
                               showingWarning ? detail.intrinsicContentSize.width : 0)
        let size = NSSize(width: min(visibleFrame.width - 16, contentWidth + 36), height: height)
        let y = min(visibleFrame.minY + 60, visibleFrame.maxY - size.height - 8)
        panel.setFrame(NSRect(x: visibleFrame.midX - size.width / 2, y: y, width: size.width, height: size.height), display: true)
        label.frame = NSRect(x: 18, y: height - 33, width: max(0, size.width - 36), height: 24)
        detail.frame = NSRect(x: 18, y: 12, width: max(0, size.width - 36), height: 20)
        panel.orderFrontRegardless()
        let work = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.generation == token else { return }
                self.hide()
            }
        }
        hideWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + Double(durationMs) / 1000, execute: work)
    }
    func hide() {
        generation &+= 1
        hideWork?.cancel()
        hideWork = nil
        showingWarning = false
        panel.orderOut(nil)
    }
    isolated deinit { hideWork?.cancel() }
}
