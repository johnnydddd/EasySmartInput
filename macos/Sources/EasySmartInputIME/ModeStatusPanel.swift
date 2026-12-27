import AppKit
import EasySmartInputBridge

@MainActor
final class ModeStatusPanel {
    private let panel = NonactivatingPanel(contentRect: .zero,
        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let label = NSTextField(labelWithString: "")
    private var hideWork: DispatchWorkItem?
    private var generation = 0

    init() {
        panel.level = .floating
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
        content.addSubview(label)
        panel.contentView = content
    }
    func show(mode: InputMode, preferences: InputPreferences, visibleFrame: NSRect) {
        guard preferences.showModeHint, visibleFrame.width > 16, visibleFrame.height > 60 else { hide(); return }
        hideWork?.cancel()
        generation &+= 1
        let token = generation
        let half = mode == .english || preferences.punctuationWidth == .half
        let width = half ? "・半形" : (preferences.punctuationWidth == .smart ? "・智慧標點" : "・全形")
        label.stringValue = (mode == .english ? "英文" : "中英混打") + width + (mode == .mixed && preferences.aiCandidateRankingEnabled ? "・AI" : "")
        let size = NSSize(width: min(visibleFrame.width - 16, label.intrinsicContentSize.width + 36), height: 44)
        let y = min(visibleFrame.minY + 60, visibleFrame.maxY - size.height - 8)
        panel.setFrame(NSRect(x: visibleFrame.midX - size.width / 2, y: y, width: size.width, height: size.height), display: true)
        label.frame = NSRect(x: 18, y: 11, width: max(0, size.width - 36), height: 24)
        panel.orderFrontRegardless()
        let work = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.generation == token else { return }
                self.panel.orderOut(nil)
            }
        }
        hideWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + Double(preferences.modeHintDurationMs) / 1000, execute: work)
    }
    func hide() {
        generation &+= 1
        hideWork?.cancel()
        hideWork = nil
        panel.orderOut(nil)
    }
    deinit { hideWork?.cancel() }
}
