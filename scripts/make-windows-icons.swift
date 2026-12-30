import AppKit
import CoreGraphics
import CoreText
import Foundation

// 產出 Windows 專用多解析度 32-bit ARGB ICO 檔案（含 16/20/24/32/48/64/256 px）。
// 針對 Windows 11「鍵盤配置（Win + 空格鍵）」與工作列小尺寸渲染，移除 macOS 外圍留白
// 並為淺色瓷白方塊補上細緻暖灰邊框，確保淺色與深色背景皆清晰銳利。

guard CommandLine.arguments.count == 2 else {
    fputs("Usage: swift make-windows-icons.swift OUTPUT_DIRECTORY\n", stderr)
    exit(64)
}

let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)

func srgb(_ hex: UInt32, alpha: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xFF) / 255,
        green: CGFloat((hex >> 8) & 0xFF) / 255,
        blue: CGFloat(hex & 0xFF) / 255,
        alpha: alpha
    )
}

func drawGlyph(_ character: UniChar, font: CTFont, in rect: CGRect, context: CGContext) {
    var ch = character
    var glyph: CGGlyph = 0
    guard CTFontGetGlyphsForCharacters(font, &ch, &glyph, 1),
          let path = CTFontCreatePathForGlyph(font, glyph, nil) else {
        fatalError("找不到必要字形")
    }
    let bounds = path.boundingBoxOfPath
    let scale = min(rect.width / bounds.width, rect.height / bounds.height)
    context.saveGState()
    context.translateBy(x: rect.midX - bounds.midX * scale, y: rect.midY - bounds.midY * scale)
    context.scaleBy(x: scale, y: scale)
    context.addPath(path)
    context.fillPath()
    context.restoreGState()
}

/// 繪製 EasySmartInput 主品牌 Logo（溫潤瓷白圓角方塊 ＋ 朱紅「中」／ 炭黑「E」）。
func drawBrandLogo(in context: CGContext, size: CGFloat) {
    let compact = size <= 32
    let inset: CGFloat = size <= 24 ? 0.5 : max(1.0, size * 0.03)
    let tile = size - inset * 2
    let radius = tile * (compact ? 0.22 : 0.213)

    context.saveGState()
    let tileRect = NSRect(x: inset, y: inset, width: tile, height: tile)
    let path = NSBezierPath(roundedRect: tileRect, xRadius: radius, yRadius: radius)
    srgb(0xF4EFE6).setFill()
    path.fill()

    // 在淺色模式（如 Win+Space 淺灰選單）下維持清晰邊界
    srgb(0x30343B, alpha: compact ? 0.22 : 0.14).setStroke()
    path.lineWidth = max(1.0, size / 64.0)
    path.stroke()

    // 換算至 300x300 設計座標系繪製字形與斜線
    context.translateBy(x: inset, y: inset)
    context.scaleBy(x: tile / 300.0, y: tile / 300.0)

    let pingFang = CTFontCreateWithName("PingFangTC-Semibold" as CFString, 1, nil)
    let helvetica = CTFontCreateWithName("HelveticaNeue-Bold" as CFString, 1, nil)

    if compact {
        context.setFillColor(srgb(0xB3392F).cgColor)
        drawGlyph(0x4E2D, font: pingFang, in: CGRect(x: 24, y: 146, width: 140, height: 136), context: context)
        context.setFillColor(srgb(0x30343B).cgColor)
        drawGlyph(0x45, font: helvetica, in: CGRect(x: 176, y: 24, width: 102, height: 134), context: context)
    } else {
        context.setFillColor(srgb(0xB3392F).cgColor)
        drawGlyph(0x4E2D, font: pingFang, in: CGRect(x: 36, y: 142, width: 122, height: 124), context: context)
        context.setFillColor(srgb(0x30343B).cgColor)
        drawGlyph(0x45, font: helvetica, in: CGRect(x: 176, y: 36, width: 88, height: 118), context: context)
    }

    let slash = NSBezierPath()
    slash.move(to: compact ? NSPoint(x: 136, y: 80) : NSPoint(x: 126, y: 98))
    slash.line(to: compact ? NSPoint(x: 192, y: 200) : NSPoint(x: 180, y: 194))
    slash.lineWidth = max(6.0, 300.0 / tile)
    slash.lineCapStyle = .round
    srgb(0x30343B, alpha: 0.65).setStroke()
    slash.stroke()
    context.restoreGState()
}

/// 繪製工作列語言列專用的中／英狀態徽章圖示。
func drawModeBadge(in context: CGContext, size: CGFloat, chinese: Bool) {
    let inset: CGFloat = size <= 24 ? 0.5 : max(1.0, size * 0.04)
    let tile = size - inset * 2
    let radius = tile * 0.22

    context.saveGState()
    let tileRect = NSRect(x: inset, y: inset, width: tile, height: tile)
    let path = NSBezierPath(roundedRect: tileRect, xRadius: radius, yRadius: radius)
    srgb(chinese ? 0xB3392F : 0x30343B).setFill()
    path.fill()

    context.translateBy(x: inset, y: inset)
    context.scaleBy(x: tile / 300.0, y: tile / 300.0)
    context.setFillColor(srgb(0xF8F6F1).cgColor)
    if chinese {
        let font = CTFontCreateWithName("PingFangTC-Semibold" as CFString, 1, nil)
        drawGlyph(0x4E2D, font: font, in: CGRect(x: 52, y: 52, width: 196, height: 196), context: context)
    } else {
        let font = CTFontCreateWithName("HelveticaNeue-Bold" as CFString, 1, nil)
        drawGlyph(0x45, font: font, in: CGRect(x: 72, y: 58, width: 156, height: 184), context: context)
    }
    context.restoreGState()
}

func renderRGBA(size: Int, draw: (CGContext) -> Void) -> (rgba: [UInt8], png: Data) {
    let bytesPerRow = size * 4
    var pixels = [UInt8](repeating: 0, count: bytesPerRow * size)
    let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)!
    let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue
    guard let context = CGContext(
        data: &pixels,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: bytesPerRow,
        space: colorSpace,
        bitmapInfo: bitmapInfo
    ) else {
        fatalError("無法建立點陣繪圖上下文")
    }
    context.clear(CGRect(x: 0, y: 0, width: size, height: size))
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    draw(context)
    NSGraphicsContext.restoreGraphicsState()

    guard let image = context.makeImage(),
          let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
        fatalError("無法編碼 PNG")
    }
    return (pixels, png)
}

func appendLE<T: FixedWidthInteger>(_ data: inout Data, _ value: T) {
    var little = value.littleEndian
    withUnsafeBytes(of: &little) { data.append(contentsOf: $0) }
}

/// 將 32-bit Premultiplied RGBA 像素轉為 Win32 ICO 標準 32-bit BGRA DIB + AND Mask。
func encodeDib32(size: Int, rgba: [UInt8]) -> Data {
    var dib = Data()
    // BITMAPINFOHEADER (40 bytes)
    appendLE(&dib, UInt32(40))
    appendLE(&dib, Int32(size))
    appendLE(&dib, Int32(size * 2)) // XOR + AND mask 高度加倍
    appendLE(&dib, UInt16(1))       // planes
    appendLE(&dib, UInt16(32))      // bitCount
    appendLE(&dib, UInt32(0))       // BI_RGB
    let xorSize = size * size * 4
    let andStride = ((size + 31) / 32) * 4
    let andSize = andStride * size
    appendLE(&dib, UInt32(xorSize + andSize))
    appendLE(&dib, Int32(0))
    appendLE(&dib, Int32(0))
    appendLE(&dib, UInt32(0))
    appendLE(&dib, UInt32(0))

    // Bottom-up BGRA（解除 premultiplied alpha 以符合 Win32 ICON 標準）
    for row in stride(from: size - 1, through: 0, by: -1) {
        for col in 0..<size {
            let idx = (row * size + col) * 4
            let a = rgba[idx + 3]
            let r: UInt8
            let g: UInt8
            let b: UInt8
            if a == 0 {
                r = 0; g = 0; b = 0
            } else if a == 255 {
                r = rgba[idx]; g = rgba[idx + 1]; b = rgba[idx + 2]
            } else {
                r = UInt8(min(255, Int(rgba[idx]) * 255 / Int(a)))
                g = UInt8(min(255, Int(rgba[idx + 1]) * 255 / Int(a)))
                b = UInt8(min(255, Int(rgba[idx + 2]) * 255 / Int(a)))
            }
            dib.append(contentsOf: [b, g, r, a])
        }
    }

    // Bottom-up 1-bit AND mask（透明像素設 1，不透明設 0）
    for row in stride(from: size - 1, through: 0, by: -1) {
        var maskRow = [UInt8](repeating: 0, count: andStride)
        for col in 0..<size {
            let alpha = rgba[(row * size + col) * 4 + 3]
            if alpha == 0 {
                maskRow[col / 8] |= UInt8(0x80 >> (col % 8))
            }
        }
        dib.append(contentsOf: maskRow)
    }
    return dib
}

func writeIco(to url: URL, sizes: [Int], draw: (CGContext, CGFloat) -> Void) throws {
    var payloads: [(size: Int, bytes: Data)] = []
    for size in sizes {
        let rendered = renderRGBA(size: size) { draw($0, CGFloat(size)) }
        // 256px 使用標準 PNG 壓縮；小於等於 64px 使用 32-bit DIB 確保所有 Win32 API 100% 相容
        let payload = size >= 256 ? rendered.png : encodeDib32(size: size, rgba: rendered.rgba)
        payloads.append((size, payload))
    }

    var ico = Data()
    // ICONDIR header (6 bytes)
    appendLE(&ico, UInt16(0))
    appendLE(&ico, UInt16(1)) // ICON
    appendLE(&ico, UInt16(payloads.count))

    var offset = UInt32(6 + payloads.count * 16)
    for item in payloads {
        let dim = item.size >= 256 ? UInt8(0) : UInt8(item.size)
        ico.append(dim)           // width
        ico.append(dim)           // height
        ico.append(0)             // color count
        ico.append(0)             // reserved
        appendLE(&ico, UInt16(1)) // planes
        appendLE(&ico, UInt16(32)) // bitCount
        appendLE(&ico, UInt32(item.bytes.count))
        appendLE(&ico, offset)
        offset += UInt32(item.bytes.count)
    }
    for item in payloads {
        ico.append(item.bytes)
    }
    try ico.write(to: url, options: .atomic)
}

let fullSizes = [16, 20, 24, 32, 48, 64, 256]
let traySizes = [16, 20, 24, 32, 48]

try writeIco(to: output.appendingPathComponent("EasySmartInput.ico"), sizes: fullSizes, draw: drawBrandLogo)
try writeIco(to: output.appendingPathComponent("ModeZh.ico"), sizes: traySizes) {
    drawModeBadge(in: $0, size: $1, chinese: true)
}
try writeIco(to: output.appendingPathComponent("ModeEn.ico"), sizes: traySizes) {
    drawModeBadge(in: $0, size: $1, chinese: false)
}

print("已成功產出 Windows 多解析度圖示於 \(output.path)")
