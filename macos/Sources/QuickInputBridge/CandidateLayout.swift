import AppKit

public enum CandidateLayout {
    public static func frame(caret: NSRect, screen: NSRect, size: NSSize) -> NSRect {
        let width = min(size.width, max(0, screen.width - 16))
        let height = min(size.height, max(0, screen.height - 16))
        let x = max(screen.minX + 8, min(caret.minX, screen.maxX - width - 8))
        let below = caret.minY - height - 6
        let preferredY = below >= screen.minY + 8 ? below : caret.maxY + 6
        let y = max(screen.minY + 8, min(preferredY, screen.maxY - height - 8))
        return NSRect(x: x, y: y, width: width, height: height)
    }
}
