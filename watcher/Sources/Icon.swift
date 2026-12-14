// Rust Data Search Watcher: the icon, drawn in code so that it can fill by any amount. The engine's own icon
// (stacked layers with a gold magnifying glass) made simple for the
// size of the menu bar: three stacked layers.
import AppKit

enum Icon {
    /// The gold of the icon: the family's pale gold on a dark menu bar, a deeper gold on a light one, where the
    /// pale one nearly vanishes.
    static func gold(dark: Bool) -> NSColor {
        dark ? NSColor(srgbRed: 0xFF / 255, green: 0xD2 / 255, blue: 0x7A / 255, alpha: 1) : NSColor(srgbRed: 0xC8 / 255, green: 0x8A / 255, blue: 0x12 / 255, alpha: 1)
    }

    /// The engine's icon made simple for the menu bar: three stacked layers. The outline is drawn in the colour
    /// of the menu bar's text; the gold fills it from the bottom, as far as the work has come. A small mark at
    /// the top right when the work is paused or stopped.
    static func make(fill: Double, paused: Bool, dark: Bool) -> NSImage {
        let size = NSSize(width: 18, height: 18)
        let image = NSImage(size: size, flipped: false) { rect in
            let ink = dark ? NSColor.white : NSColor.black
            let layers = NSBezierPath()
            layers.lineWidth = 1.6
            layers.lineCapStyle = .round
            layers.lineJoinStyle = .round
            // The top layer, a flat diamond.
            layers.move(to: NSPoint(x: 9, y: 16))
            layers.line(to: NSPoint(x: 16, y: 12.5))
            layers.line(to: NSPoint(x: 9, y: 9))
            layers.line(to: NSPoint(x: 2, y: 12.5))
            layers.close()
            // The two layers under it.
            for y in [8.5, 4.5] {
                layers.move(to: NSPoint(x: 2, y: y + 0.5))
                layers.line(to: NSPoint(x: 9, y: y - 3))
                layers.line(to: NSPoint(x: 16, y: y + 0.5))
            }
            // The gold, from the bottom.
            let height = CGFloat(goldTop(fill: fill))
            NSGraphicsContext.saveGraphicsState()
            NSBezierPath(rect: NSRect(x: 0, y: 0, width: rect.width, height: height)).addClip()
            let solid = NSBezierPath()
            solid.move(to: NSPoint(x: 9, y: 16))
            solid.line(to: NSPoint(x: 16, y: 12.5))
            solid.line(to: NSPoint(x: 16, y: 5))
            solid.line(to: NSPoint(x: 9, y: 1.5))
            solid.line(to: NSPoint(x: 2, y: 5))
            solid.line(to: NSPoint(x: 2, y: 12.5))
            solid.close()
            gold(dark: dark).setFill()
            solid.fill()
            NSGraphicsContext.restoreGraphicsState()
            ink.setStroke()
            layers.stroke()
            if paused {
                // Two short bars: paused.
                ink.setFill()
                NSBezierPath(rect: NSRect(x: 13, y: 13.5, width: 1.6, height: 4)).fill()
                NSBezierPath(rect: NSRect(x: 15.8, y: 13.5, width: 1.6, height: 4)).fill()
            }
            return true
        }
        image.isTemplate = false  // deliberately the one coloured icon in the menu bar
        return image
    }

    /// A line of the menu with its blocks in gold.
    static func goldBlocks(_ line: String, font: NSFont) -> NSAttributedString {
        let out = NSMutableAttributedString(string: line, attributes: [.font: font, .foregroundColor: NSColor.labelColor])
        let ns = line as NSString
        var at = 0
        while at < ns.length {
            let r = ns.rangeOfCharacter(from: CharacterSet(charactersIn: "\u{2588}"), options: [], range: NSRange(location: at, length: ns.length - at))
            if r.location == NSNotFound { break }
            out.addAttribute(.foregroundColor, value: gold(dark: false), range: r)
            at = r.location + r.length
        }
        return out
    }
}
