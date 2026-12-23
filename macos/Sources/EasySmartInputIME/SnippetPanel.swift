import AppKit
import EasySmartInputBridge

@MainActor
final class SnippetPanel: NSObject {
    private let panel = NonactivatingPanel(contentRect: .zero,
        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let title = NSTextField(labelWithString: "")
    private let preview = NSTextField(wrappingLabelWithString: "")
    private var suggestion: TextSnippet?
    var onConfirm: ((String) -> Void)?

    override init() {
        super.init()
        panel.level = .floating
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.setAccessibilityLabel("EasySmartInput 快捷片語提示")
        let content = NSVisualEffectView()
        content.material = .popover
        content.state = .active
        content.wantsLayer = true
        content.layer?.cornerRadius = 10
        content.layer?.masksToBounds = true
        panel.contentView = content
        title.font = .monospacedSystemFont(ofSize: 12, weight: .medium)
        title.textColor = .secondaryLabelColor
        preview.font = .systemFont(ofSize: 14)
        preview.maximumNumberOfLines = 3
        preview.lineBreakMode = .byTruncatingTail
        let button = NSButton(title: "Tab 插入", target: self, action: #selector(confirm))
        button.refusesFirstResponder = true
        let hint = NSTextField(labelWithString: "Esc 關閉提示")
        hint.font = .systemFont(ofSize: 11)
        hint.textColor = .secondaryLabelColor
        let footer = NSStackView(views: [button, hint])
        footer.orientation = .horizontal
        footer.spacing = 12
        let stack = NSStackView(views: [title, preview, footer])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 14),
            stack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -14),
            stack.topAnchor.constraint(equalTo: content.topAnchor, constant: 12),
            stack.bottomAnchor.constraint(lessThanOrEqualTo: content.bottomAnchor, constant: -12),
            preview.widthAnchor.constraint(equalTo: stack.widthAnchor),
            preview.heightAnchor.constraint(equalToConstant: 54)
        ])
    }
    func update(_ suggestion: TextSnippet, caretRect: NSRect, visibleFrame: NSRect) {
        self.suggestion = suggestion
        title.stringValue = "快捷片語 · " + suggestion.trigger
        preview.stringValue = suggestion.expansion
        preview.toolTip = suggestion.expansion
        panel.setFrame(CandidateLayout.frame(caret: caretRect, screen: visibleFrame,
            size: NSSize(width: 380, height: 144)), display: true)
        panel.orderFrontRegardless()
    }
    func hide() { suggestion = nil; panel.orderOut(nil) }
    @objc private func confirm() {
        guard let suggestion else { return }
        onConfirm?(suggestion.trigger)
    }
}
