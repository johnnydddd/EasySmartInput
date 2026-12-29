import AppKit
import CoreGraphics
import CoreText

guard CommandLine.arguments.count == 2 else {
    fputs("Usage: swift make-icons.swift OUTPUT_DIRECTORY\n", stderr)
    exit(64)
}

let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let iconset = output.appendingPathComponent("EasySmartInput.iconset", isDirectory: true)
try FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)

func color(_ value: UInt32) -> NSColor {
    NSColor(srgbRed: CGFloat((value >> 16) & 255) / 255,
            green: CGFloat((value >> 8) & 255) / 255,
            blue: CGFloat(value & 255) / 255, alpha: 1)
}

func drawText(_ value: String, in rect: NSRect, font: NSFont, ink: NSColor) {
    (value as NSString).draw(in: rect, withAttributes: [.font: font, .foregroundColor: ink])
}

func drawApp(in context: CGContext, size: CGFloat, compact: Bool = false) {
    context.saveGState()
    // The approved 300-point tile is inset on a transparent macOS icon canvas.
    context.translateBy(x: size / 16, y: size / 16)
    context.scaleBy(x: size * 0.875 / 300, y: size * 0.875 / 300)
    color(0xF4EFE6).setFill()
    NSBezierPath(roundedRect: NSRect(x: 0, y: 0, width: 300, height: 300),
                 xRadius: 64, yRadius: 64).fill()
    if compact {
        // Give the 16/32pt variants larger glyphs while retaining the diagonal layout.
        context.setFillColor(color(0xB3392F).cgColor)
        drawGlyph(0x4E2D, font: CTFontCreateWithName("PingFangTC-Semibold" as CFString, 1, nil),
                  in: CGRect(x: 28, y: 145, width: 136, height: 136), context: context)
        context.setFillColor(color(0x30343B).cgColor)
        drawGlyph(0x45, font: CTFontCreateWithName("HelveticaNeue-Bold" as CFString, 1, nil),
                  in: CGRect(x: 180, y: 30, width: 100, height: 135), context: context)
    } else {
        drawText("中", in: NSRect(x: 42, y: 136, width: 126, height: 128),
                 font: NSFont(name: "PingFangTC-Semibold", size: 104)!, ink: color(0xB3392F))
        drawText("E", in: NSRect(x: 175, y: 35, width: 88, height: 122),
                 font: .systemFont(ofSize: 108, weight: .semibold), ink: color(0x30343B))
    }
    let slash = NSBezierPath()
    slash.move(to: compact ? NSPoint(x: 140, y: 86) : NSPoint(x: 128, y: 104))
    slash.line(to: compact ? NSPoint(x: 194, y: 198) : NSPoint(x: 178, y: 190))
    // Give the smallest icon a minimum one-pixel separator.
    slash.lineWidth = max(5, 300 / (size * 0.875))
    slash.lineCapStyle = .round
    color(0x30343B).withAlphaComponent(0.65).setStroke()
    slash.stroke()
    context.restoreGState()
}

func drawGlyph(_ character: UniChar, font: CTFont, in rect: CGRect, context: CGContext) {
    var character = character
    var glyph: CGGlyph = 0
    guard CTFontGetGlyphsForCharacters(font, &character, &glyph, 1),
          let path = CTFontCreatePathForGlyph(font, glyph, nil) else {
        fatalError("Required icon glyph is unavailable")
    }
    let bounds = path.boundingBoxOfPath
    let scale = min(rect.width / bounds.width, rect.height / bounds.height)
    context.saveGState()
    context.translateBy(x: rect.midX - bounds.midX * scale,
                        y: rect.midY - bounds.midY * scale)
    context.scaleBy(x: scale, y: scale)
    context.addPath(path)
    context.fillPath()
    context.restoreGState()
}

func drawMenu(in context: CGContext) {
    // Only ink has opacity. The system can tint the alpha mask for either
    // menu-bar appearance without turning a filled tile into a square.
    context.setFillColor(CGColor(gray: 0, alpha: 1))
    let chinese = CTFontCreateWithName("PingFangTC-Semibold" as CFString, 1, nil)
    drawGlyph(0x4E2D, font: chinese, in: CGRect(x: 0.5, y: 1.1, width: 10.5, height: 13.8), context: context)
    let english = CTFontCreateWithName("HelveticaNeue-Bold" as CFString, 1, nil)
    drawGlyph(0x45, font: english, in: CGRect(x: 14.5, y: 2.5, width: 7, height: 11), context: context)
    context.setStrokeColor(CGColor(gray: 0, alpha: 1))
    context.setLineWidth(1)
    context.setLineCap(.round)
    context.move(to: CGPoint(x: 11.5, y: 1.5))
    context.addLine(to: CGPoint(x: 14.0, y: 14.5))
    context.strokePath()
}

func png(_ name: String, size: Int, height: Int? = nil, draw: (CGContext) -> Void) throws {
    let height = height ?? size
    guard let space = CGColorSpace(name: CGColorSpace.sRGB),
          let context = CGContext(data: nil, width: size, height: height,
                                  bitsPerComponent: 8, bytesPerRow: size * 4, space: space,
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
        fatalError("Could not create icon bitmap")
    }
    context.clear(CGRect(x: 0, y: 0, width: size, height: height))
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    draw(context)
    NSGraphicsContext.restoreGraphicsState()
    guard let image = context.makeImage(),
          let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
        fatalError("Could not encode icon bitmap")
    }
    try data.write(to: output.appendingPathComponent(name))
}

func pdf(_ name: String, size: CGFloat, height: CGFloat? = nil, draw: (CGContext) -> Void) {
    var bounds = CGRect(x: 0, y: 0, width: size, height: height ?? size)
    guard let consumer = CGDataConsumer(url: output.appendingPathComponent(name) as CFURL),
          let context = CGContext(consumer: consumer, mediaBox: &bounds, nil) else {
        fatalError("Could not create icon PDF")
    }
    context.beginPDFPage(nil)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    draw(context)
    NSGraphicsContext.restoreGraphicsState()
    context.endPDFPage()
    context.closePDF()
}

let inputIcons = output.appendingPathComponent("InputSource.iconset", isDirectory: true)
try FileManager.default.createDirectory(at: inputIcons, withIntermediateDirectories: true)
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let pixels = points * scale
        let suffix = scale == 2 ? "@2x" : ""
        // The input switcher can tint the bundle icon using only its alpha channel.
        try png("InputSource.iconset/icon_\(points)x\(points)\(suffix).png", size: pixels) {
            let scale = CGFloat(pixels) / 24
            $0.scaleBy(x: scale, y: scale)
            $0.translateBy(x: 1, y: 4)
            drawMenu(in: $0)
        }
        try png("EasySmartInput.iconset/icon_\(points)x\(points)\(suffix).png", size: pixels) {
            drawApp(in: $0, size: CGFloat(pixels), compact: points <= 32)
        }
    }
}
try png("EasySmartInput-1024.png", size: 1024) { drawApp(in: $0, size: 1024) }
pdf("EasySmartInput-app.pdf", size: 1024) { drawApp(in: $0, size: 1024) }
pdf("EasySmartInput-menu-template-v2.pdf", size: 22, height: 16) { drawMenu(in: $0) }
for scale in [1, 2] {
    try png("EasySmartInput-menu-\(22 * scale)x\(16 * scale).png", size: 22 * scale, height: 16 * scale) {
        $0.scaleBy(x: CGFloat(scale), y: CGFloat(scale))
        drawMenu(in: $0)
    }
}
print("Generated EasySmartInput App and input-menu icons in \(output.path)")
