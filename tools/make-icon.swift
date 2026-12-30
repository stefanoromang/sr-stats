// Draws the app icon (not a logo: the project has none): a black plate, a thin red frame with corner
// brackets and a yellow live graph over a red one, as in the menu-bar chips. Writes brand/AppIcon.icns.
// Usage: swift tools/make-icon.swift
import AppKit

func png(_ px: Int, _ path: String) {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
                               samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                               bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let s = CGFloat(px) / 1024
    let red = NSColor(srgbRed: 1, green: 0.102, blue: 0.102, alpha: 1)
    let yellow = NSColor(srgbRed: 1, green: 0.949, blue: 0, alpha: 1)
    // macOS icon grid: 824 x 824 plate, 185 corner radius, centred.
    let plate = NSRect(x: 100 * s, y: 100 * s, width: 824 * s, height: 824 * s)
    NSColor.black.setFill()
    NSBezierPath(roundedRect: plate, xRadius: 185 * s, yRadius: 185 * s).fill()
    let frame = NSBezierPath(roundedRect: plate.insetBy(dx: 10 * s, dy: 10 * s), xRadius: 176 * s, yRadius: 176 * s)
    frame.lineWidth = max(1, 10 * s)
    red.withAlphaComponent(0.9).setStroke()
    frame.stroke()
    // Corner brackets around the graph area.
    let g = NSRect(x: 230 * s, y: 270 * s, width: 564 * s, height: 484 * s)
    let b = NSBezierPath()
    let len = 70 * s
    for (cx, cy, dx, dy) in [(g.minX, g.minY, 1.0, 1.0), (g.maxX, g.minY, -1.0, 1.0), (g.minX, g.maxY, 1.0, -1.0), (g.maxX, g.maxY, -1.0, -1.0)] {
        b.move(to: NSPoint(x: cx + CGFloat(dx) * len, y: cy))
        b.line(to: NSPoint(x: cx, y: cy))
        b.line(to: NSPoint(x: cx, y: cy + CGFloat(dy) * len))
    }
    b.lineWidth = max(1, 14 * s)
    red.setStroke()
    b.stroke()
    func line(_ pts: [Double], _ c: NSColor, _ w: CGFloat) {
        let p = NSBezierPath()
        for (i, v) in pts.enumerated() {
            let pt = NSPoint(x: g.minX + 40 * s + CGFloat(i) * (g.width - 80 * s) / CGFloat(pts.count - 1),
                             y: g.minY + 50 * s + CGFloat(v) * (g.height - 100 * s))
            i == 0 ? p.move(to: pt) : p.line(to: pt)
        }
        p.lineWidth = max(1, w * s)
        p.lineJoinStyle = .round
        p.lineCapStyle = .round
        c.setStroke()
        p.stroke()
    }
    line([0.15, 0.22, 0.18, 0.35, 0.28, 0.30, 0.20, 0.26], red, 22)
    line([0.30, 0.45, 0.38, 0.72, 0.55, 0.90, 0.62, 0.80], yellow, 30)
    NSGraphicsContext.restoreGraphicsState()
    try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: path))
}

let dir = URL(fileURLWithPath: CommandLine.arguments.first!).deletingLastPathComponent().deletingLastPathComponent()
let set = dir.appendingPathComponent("brand/AppIcon.iconset").path
try? FileManager.default.createDirectory(atPath: set, withIntermediateDirectories: true)
for pt in [16, 32, 128, 256, 512] {
    png(pt, "\(set)/icon_\(pt)x\(pt).png")
    png(pt * 2, "\(set)/icon_\(pt)x\(pt)@2x.png")
}
let task = Process()
task.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
task.arguments = ["-c", "icns", set, "-o", dir.appendingPathComponent("brand/AppIcon.icns").path]
try! task.run(); task.waitUntilExit()
try? FileManager.default.removeItem(atPath: set)
print("wrote brand/AppIcon.icns")
