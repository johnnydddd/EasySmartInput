import AppKit
import EasySmartInputBridge

final class NonactivatingPanel: NSPanel {
    override init(contentRect: NSRect, styleMask: NSWindow.StyleMask,
                  backing: NSWindow.BackingStoreType, defer flag: Bool) {
        super.init(contentRect: contentRect, styleMask: styleMask, backing: backing, defer: flag)
        level = .popUpMenu
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    }
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}
private final class CandidateControl: NSButton {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

@MainActor
final class CandidatePanel: NSObject {
    private let panel = NonactivatingPanel(contentRect: .zero,
        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let scroll = NSScrollView()
    private let document = NSView()
    private let hint = NSTextField(labelWithString: "")
    private let previous = CandidateControl(title: "‹", target: nil, action: nil)
    private let next = CandidateControl(title: "›", target: nil, action: nil)
    private struct Row {
        let cell: NSView
        let button: CandidateControl
        let pin: CandidateControl
    }
    private var rows: [Row] = []
    private var candidates: [Candidate] = []
    private var reading: String?
    private var pinFeedback: (message: String, error: String?)?
    var onSelect: ((Int) -> Void)?
    var onHighlight: ((Int) -> Void)?
    var onPin: ((PinnedCandidate, Bool) -> String?)?

    override init() {
        super.init()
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
        content.setAccessibilityLabel("EasySmartInput 候選字")
        panel.contentView = content
        scroll.documentView = document
        scroll.drawsBackground = false
        scroll.scrollerStyle = .overlay
        scroll.autohidesScrollers = true
        hint.font = .systemFont(ofSize: 11)
        hint.textColor = .secondaryLabelColor
        hint.lineBreakMode = .byTruncatingTail
        for button in [previous, next] {
            button.target = self
            button.action = #selector(changePage(_:))
            button.bezelStyle = .rounded
            button.refusesFirstResponder = true
        }
        previous.toolTip = "上一頁（Page Up）"
        previous.setAccessibilityLabel("上一頁候選字")
        next.toolTip = "下一頁（Page Down）"
        next.setAccessibilityLabel("下一頁候選字")
        [scroll, hint, previous, next].forEach { content.addSubview($0) }
    }

    func update(_ response: EngineResponse, caretRect: NSRect, visibleFrame: NSRect) {
        guard !response.candidates.isEmpty else { hide(); return }
        candidates = response.candidates
        reading = response.candidateReading
        let prefs = response.preferences ?? .init()
        let columns = response.candidateColumns
        let rowsPerColumn = prefs.candidatePageSize
        let page = CandidatePage(count: candidates.count, selectedIndex: response.selectedIndex,
                                 pageSize: rowsPerColumn * columns)
        let activeColumn = (response.selectedIndex ?? 0) / rowsPerColumn
        let visibleRows = min(rowsPerColumn, page.indices.count)
        let horizontal = prefs.candidateOrientation == .horizontal
        let font = NSFont.systemFont(ofSize: CGFloat(prefs.candidateFontSize))
        let rowHeight = max(29, font.pointSize + 14)
        let widths = page.indices.map { index -> CGFloat in
            let text = candidates[index].menuTitle as NSString
            return min(260, max(90, text.size(withAttributes: [.font: font]).width + 64))
        }
        let totalWidth = widths.reduce(0, +)
        let columnWidth = max(116, widths.max() ?? 0)
        let verticalWidth = max(270, columnWidth * CGFloat(columns) + 16)
        let width = horizontal ? min(720, max(270, totalWidth + 16)) : verticalWidth
        let height = (horizontal ? rowHeight + (totalWidth > width - 16 ? 12 : 0) : CGFloat(visibleRows) * rowHeight) + 46
        let frame = CandidateLayout.frame(caret: caretRect, screen: visibleFrame,
            size: NSSize(width: width, height: height))
        if panel.frame != frame { panel.setFrame(frame, display: true) }
        let actual = panel.frame.size
        scroll.frame = NSRect(x: 8, y: 38, width: max(0, actual.width - 16), height: max(0, actual.height - 46))
        scroll.hasVerticalScroller = !horizontal
        scroll.hasHorizontalScroller = horizontal || (columns > 1 && scroll.frame.width < CGFloat(columns) * 90)
        hint.toolTip = nil
        hint.textColor = .secondaryLabelColor
        let instructions: String
        if horizontal {
            instructions = "← →／↑ ↓ 選字"
        } else if columns > 1 {
            instructions = "← → 換欄 · 首欄 ← 收合 · 數字選本欄"
        } else {
            instructions = candidates.count > rowsPerColumn ? "↑ ↓ 選字 · → 展開" : "↑ ↓ 選字"
        }
        hint.stringValue = instructions + " · \(page.pageIndex + 1) / \(page.pageCount)"
        if let feedback = pinFeedback {
            hint.stringValue = feedback.message
            hint.toolTip = feedback.error ?? feedback.message
            hint.textColor = feedback.error == nil ? .labelColor : .systemRed
            pinFeedback = nil
        }
        hint.frame = NSRect(x: 12, y: 12, width: max(0, actual.width - 104), height: 16)
        previous.frame = NSRect(x: actual.width - 76, y: 6, width: 28, height: 26)
        next.frame = NSRect(x: actual.width - 42, y: 6, width: 28, height: 26)
        previous.tag = page.previousIndex ?? -1; previous.isEnabled = page.previousIndex != nil
        next.tag = page.nextIndex ?? -1; next.isEnabled = page.nextIndex != nil
        while rows.count < page.indices.count {
            let cell = NSView()
            cell.wantsLayer = true
            cell.layer?.cornerRadius = 6
            let button = CandidateControl(title: "", target: self, action: #selector(confirm(_:)))
            button.alignment = .left
            button.isBordered = false
            button.refusesFirstResponder = true
            button.cell?.lineBreakMode = .byTruncatingMiddle
            let pin = CandidateControl(title: "", target: self, action: #selector(togglePin(_:)))
            pin.imagePosition = .imageOnly
            pin.isBordered = false
            pin.refusesFirstResponder = true
            cell.addSubview(button)
            cell.addSubview(pin)
            document.addSubview(cell)
            rows.append(Row(cell: cell, button: button, pin: pin))
        }
        for (index, row) in rows.enumerated() {
            row.cell.isHidden = index >= page.indices.count
        }
        let cellWidth = max(90, floor(scroll.frame.width / CGFloat(columns)))
        let documentWidth = horizontal ? totalWidth : cellWidth * CGFloat(columns)
        let documentHeight = horizontal ? rowHeight : CGFloat(visibleRows) * rowHeight
        document.frame = NSRect(x: 0, y: 0, width: documentWidth, height: documentHeight)
        var x: CGFloat = 0
        var selectedFrame: NSRect?
        for (offset, index) in page.indices.enumerated() {
            let rowIndex = offset % rowsPerColumn
            if !horizontal { x = CGFloat(offset / rowsPerColumn) * cellWidth }
            let width = horizontal ? widths[offset] : cellWidth
            let y = horizontal ? CGFloat(0) : documentHeight - CGFloat(rowIndex + 1) * rowHeight
            let row = rows[offset]
            let cell = row.cell
            cell.frame = NSRect(x: x, y: y, width: width, height: rowHeight)
            let selected = response.selectedIndex == index
            cell.layer?.backgroundColor = selected ? NSColor.selectedContentBackgroundColor.cgColor : NSColor.clear.cgColor
            let candidate = candidates[index]
            let hasPin = candidate.kind == "chinese" && reading != nil
            let button = row.button
            let numbered = index / rowsPerColumn == activeColumn && rowIndex < 9
            button.title = numbered ? "\(rowIndex + 1)  \(candidate.menuTitle)" : candidate.menuTitle
            button.frame = NSRect(x: 8, y: 3, width: max(0, width - (hasPin ? 38 : 16)), height: rowHeight - 6)
            button.font = font
            button.contentTintColor = selected ? .selectedMenuItemTextColor : .labelColor
            button.toolTip = candidate.kind == "raw" ? candidate.menuTitle : candidate.text
            button.tag = index
            let pin = row.pin
            pin.isHidden = !hasPin
            if hasPin {
                pin.image = NSImage(systemSymbolName: candidate.isPinned ? "star.fill" : "star", accessibilityDescription: nil)
                pin.frame = NSRect(x: width - 27, y: (rowHeight - 22) / 2, width: 22, height: 22)
                pin.contentTintColor = candidate.isPinned ? .systemOrange : (selected ? .selectedMenuItemTextColor : .secondaryLabelColor)
                pin.tag = index
                pin.toolTip = candidate.isPinned ? "取消置頂" : "置頂此讀音的候選詞"
                pin.setAccessibilityLabel((candidate.isPinned ? "取消置頂 " : "置頂 ") + candidate.menuTitle)
            }
            if selected { selectedFrame = cell.frame }
            if horizontal { x += width }
        }
        if let selectedFrame {
            let origin = NSPoint(
                x: scroll.hasHorizontalScroller ? max(0, min(selectedFrame.minX, documentWidth - scroll.contentSize.width)) : 0,
                y: horizontal ? 0 : max(0, min(selectedFrame.minY, documentHeight - scroll.contentSize.height)))
            scroll.contentView.scroll(to: origin)
            scroll.reflectScrolledClipView(scroll.contentView)
        }
        if !panel.isVisible { panel.orderFrontRegardless() }
    }
    func hide() {
        pinFeedback = nil
        if panel.isVisible { panel.orderOut(nil) }
    }
    @objc private func confirm(_ sender: NSButton) {
        if candidates.indices.contains(sender.tag) { onSelect?(sender.tag) }
    }
    @objc private func togglePin(_ sender: NSButton) {
        guard let reading, candidates.indices.contains(sender.tag), candidates[sender.tag].kind == "chinese" else { return }
        let candidate = candidates[sender.tag]
        guard let onPin else { return }
        let message = (candidate.isPinned ? "已取消置頂「" : "已置頂「") + candidate.menuTitle + "」"
        let error = onPin(.init(reading: reading, text: candidate.text), !candidate.isPinned)
        let status = error == nil ? message : "無法儲存置頂，請重試"
        hint.stringValue = status
        hint.toolTip = error ?? status
        hint.textColor = error == nil ? .labelColor : .systemRed
        // IMK schedules the refreshed panel after resolving the host window.
        pinFeedback = (status, error)
    }
    @objc private func changePage(_ sender: NSButton) {
        if candidates.indices.contains(sender.tag) { onHighlight?(sender.tag) }
    }
}
