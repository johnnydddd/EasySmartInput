import Foundation
import CoreGraphics
import CoreText

let url = URL(fileURLWithPath: CommandLine.arguments[1])
var bounds = CGRect(x: 0, y: 0, width: 18, height: 18)
guard let consumer = CGDataConsumer(url: url as CFURL),
      let context = CGContext(consumer: consumer, mediaBox: &bounds, nil) else { exit(1) }
context.beginPDFPage(nil)
let font = CTFontCreateWithName("PingFangTC-Semibold" as CFString, 15, nil)
let line = CTLineCreateWithAttributedString(NSAttributedString(string: "快", attributes: [
    NSAttributedString.Key(kCTFontAttributeName as String): font,
    NSAttributedString.Key(kCTForegroundColorAttributeName as String): CGColor(gray: 0, alpha: 1)
]))
let width = CTLineGetTypographicBounds(line, nil, nil, nil)
context.textPosition = CGPoint(x: (18-width)/2, y: 4)
CTLineDraw(line, context)
context.endPDFPage()
context.closePDF()
