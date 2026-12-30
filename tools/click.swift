// Test helper: moves the pointer to (x, y), waits for it to settle, then clicks. "right" as a third
// argument right-clicks. Coordinates are screen points, top-left origin.
import CoreGraphics
import Foundation
let a = CommandLine.arguments
let p = CGPoint(x: Double(a[1])!, y: Double(a[2])!)
let right = a.count > 3 && a[3] == "right"
let (d, u, b): (CGEventType, CGEventType, CGMouseButton) = right ? (.rightMouseDown, .rightMouseUp, .right) : (.leftMouseDown, .leftMouseUp, .left)
let src = CGEventSource(stateID: .hidSystemState)
CGWarpMouseCursorPosition(p)
CGEvent(mouseEventSource: src, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
usleep(120_000)
CGEvent(mouseEventSource: src, mouseType: d, mouseCursorPosition: p, mouseButton: b)?.post(tap: .cghidEventTap)
usleep(50_000)
CGEvent(mouseEventSource: src, mouseType: u, mouseCursorPosition: p, mouseButton: b)?.post(tap: .cghidEventTap)
