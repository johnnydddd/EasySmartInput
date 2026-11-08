import AppKit
import QuickInputBridge

private final class NonactivatingPanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}
private final class CandidateTable: NSTableView {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

@MainActor
final class CandidatePanel: NSObject, NSTableViewDataSource, NSTableViewDelegate {
    private let panel = NonactivatingPanel(contentRect: .zero,
        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let table = CandidateTable()
    private let scroll = NSScrollView()
    private var candidates: [Candidate] = []
    var onSelect: ((Int) -> Void)?

    override init() {
        super.init()
        panel.level = .floating
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        let content = NSVisualEffectView()
        content.material = .popover
        content.state = .active
        content.wantsLayer = true
        content.layer?.cornerRadius = 10
        content.layer?.masksToBounds = true
        panel.contentView = content
        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("candidate"))
        table.addTableColumn(column)
        table.headerView = nil
        table.rowHeight = 29
        table.backgroundColor = .clear
        table.intercellSpacing = .zero
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.action = #selector(clickedCandidate)
        table.setAccessibilityLabel("QuickInput 候選字")
        scroll.documentView = table
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.translatesAutoresizingMaskIntoConstraints = false
        let hint = NSTextField(labelWithString: "↑ ↓ 選字   Enter 確認   Esc 返回")
        hint.font = .systemFont(ofSize: 11)
        hint.textColor = .secondaryLabelColor
        hint.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(scroll)
        content.addSubview(hint)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: content.topAnchor, constant: 8),
            scroll.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 8),
            scroll.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -8),
            scroll.bottomAnchor.constraint(equalTo: hint.topAnchor, constant: -6),
            hint.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 12),
            hint.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -10)
        ])
    }
    func update(candidates: [Candidate], selectedIndex: Int?, caretRect: NSRect, visibleFrame: NSRect) {
        guard !candidates.isEmpty else { hide(); return }
        self.candidates = candidates
        table.reloadData()
        let font = NSFont.systemFont(ofSize: 15)
        let textWidth = candidates.map { ($0.text as NSString).size(withAttributes: [.font: font]).width }.max() ?? 200
        let size = NSSize(width: min(480, max(270, textWidth + 70)),
                          height: CGFloat(min(8, candidates.count)) * 29 + 44)
        panel.setFrame(CandidateLayout.frame(caret: caretRect, screen: visibleFrame, size: size), display: true)
        table.tableColumns.first?.width = panel.frame.width - 34
        if let index = selectedIndex, candidates.indices.contains(index) {
            table.selectRowIndexes(IndexSet(integer: index), byExtendingSelection: false)
            table.scrollRowToVisible(index)
        }
        panel.orderFrontRegardless()
    }
    func hide() { panel.orderOut(nil) }
    func numberOfRows(in tableView: NSTableView) -> Int { candidates.count }
    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let candidate = candidates[row]
        let text = NSTextField(labelWithString: candidate.text + (candidate.kind == "raw" ? "   原文" : ""))
        text.font = .systemFont(ofSize: 15)
        text.lineBreakMode = .byTruncatingMiddle
        text.toolTip = candidate.text
        return text
    }
    @objc private func clickedCandidate() {
        let row = table.clickedRow
        if candidates.indices.contains(row) { onSelect?(row) }
    }
}
