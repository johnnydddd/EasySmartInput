import AppKit

/// IMK clients occasionally return origin rectangles even for a marked
/// character in the middle of their window. Validate before laying out UI.
public enum TextAnchorResolver {
    public static func resolve(_ candidates: [NSRect], screens: [NSRect],
                               window: NSRect?, primaryScreenTop: CGFloat) -> NSRect? {
        for candidate in candidates {
            let rect = candidate.standardized
            if isValid(rect, screens: screens, window: window) { return rect }
        }
        // Some clients expose Quartz's top-left coordinates. Only interpret
        // them that way when the unconverted rectangles were invalid and the
        // converted rectangle lies in the known input window.
        if let window {
            for candidate in candidates {
                let rect = candidate.standardized
                let flipped = NSRect(x: rect.minX, y: primaryScreenTop - rect.maxY,
                                     width: rect.width, height: rect.height)
                if isValid(flipped, screens: screens, window: window) { return flipped }
            }
        }
        return nil
    }

    public static func isValid(_ rect: NSRect, screens: [NSRect], window: NSRect?) -> Bool {
        guard rect.minX.isFinite, rect.minY.isFinite, rect.width.isFinite, rect.height.isFinite,
              rect.height >= 1, rect.height <= 240, rect.width >= 0, rect.width <= 1000 else { return false }
        let point = NSPoint(x: rect.midX, y: rect.midY)
        guard let screen = screens.first(where: { $0.contains(point) }) else { return false }
        // A one-pixel caret at a display origin is a common unimplemented
        // rectangle, including a top-left Quartz origin converted to AppKit.
        let atLeftEdge = abs(rect.minX - screen.minX) <= 1
        let atVerticalEdge = abs(rect.minY - screen.minY) <= 2
            || abs(rect.maxY - screen.maxY) <= 2
        guard !(atLeftEdge && (atVerticalEdge || rect.width <= 1)) else { return false }
        if let window, !window.insetBy(dx: -10, dy: -10).contains(point) { return false }
        return true
    }
}
