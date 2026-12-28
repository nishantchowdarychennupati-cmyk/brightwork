// Presses the left mouse button at a place on the screen:  swift tests/ui/click.swift <x> <y>
import CoreGraphics
import Foundation

let n = CommandLine.arguments.dropFirst().compactMap { Double($0) }
for kind in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
    CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: CGPoint(x: n[0], y: n[1]), mouseButton: .left)?.post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.12)
}
