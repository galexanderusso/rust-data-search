// Draws the icon at several fills on a light and a dark menu bar into one picture, to look at.
//   preview <file.png>
import AppKit

let fills: [Double] = [0.033, 0.1, 0.25, 0.5, 0.75, 1]
let scale: CGFloat = 4  // a picture larger than the screen's, so that the icon can be seen well
let cell = 30 * scale
let width = cell * CGFloat(fills.count + 1), height = cell * 2
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(width), pixelsHigh: Int(height), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
for (row, dark) in [true, false].enumerated() {
    let y = CGFloat(row) * cell
    (dark ? NSColor(white: 0.16, alpha: 1) : NSColor(white: 0.93, alpha: 1)).setFill()
    NSRect(x: 0, y: y, width: width, height: cell).fill()
    for (i, f) in (fills + [0.5]).enumerated() {
        let image = Icon.make(fill: f, paused: i == fills.count, dark: dark)
        image.draw(in: NSRect(x: CGFloat(i) * cell + 6 * scale, y: y + 6 * scale, width: 18 * scale, height: 18 * scale))
    }
}
NSGraphicsContext.restoreGraphicsState()
let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "icon-preview.png"
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
print(out)
