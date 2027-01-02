// Menggambar icon.icns. Hanya perlu dijalankan lagi bila gambarnya diubah, dari apps/macos/package:
//   swift helper/icon.swift
import AppKit

/// Ukuran kanvas dan bentuk ikon dari panduan Apple.
let canvas = 1024.0
let shape = NSRect(x: 100, y: 100, width: 824, height: 824)

func color(_ hex: Int) -> NSColor {
    NSColor(
        srgbRed: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255,
        blue: Double(hex & 255) / 255, alpha: 1)
}

func bar(_ x: Double, _ y: Double, _ width: Double, _ height: Double, _ fill: NSColor) {
    let radius = min(width, height) / 2
    fill.setFill()
    NSBezierPath(
        roundedRect: NSRect(x: x, y: y, width: width, height: height),
        xRadius: radius, yRadius: radius
    ).fill()
}

func draw() {
    let square = NSBezierPath(roundedRect: shape, xRadius: 185, yRadius: 185)
    NSGraphicsContext.saveGraphicsState()
    let shadow = NSShadow()
    shadow.shadowColor = NSColor.black.withAlphaComponent(0.3)
    shadow.shadowBlurRadius = 20
    shadow.shadowOffset = NSSize(width: 0, height: -10)
    shadow.set()
    color(0xF2A33A).setFill()
    square.fill()
    NSGraphicsContext.restoreGraphicsState()

    square.addClip()
    NSGradient(starting: color(0xF7B955), ending: color(0xE98A2B))!.draw(in: shape, angle: -90)

    // Notch menempel di tepi atas. Sudut atasnya di luar bentuk ikon, jadi tidak terlihat.
    NSColor.black.setFill()
    NSBezierPath(
        roundedRect: NSRect(x: 262, y: 390, width: 500, height: 700), xRadius: 96, yRadius: 96
    ).fill()

    // Visualizer, lalu baris yang sedang dinyanyikan dan baris berikutnya.
    for (index, height) in [72.0, 132, 96, 152, 60].enumerated() {
        bar(400 + Double(index) * 48, 760 - height / 2, 32, height, color(0xF7B955))
    }
    bar(332, 572, 360, 56, .white)
    bar(387, 484, 250, 40, color(0x8A8A8E))
}

func png(_ pixels: Int) -> Data {
    let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    let scale = NSAffineTransform()
    scale.scale(by: Double(pixels) / canvas)
    scale.concat()
    draw()
    return bitmap.representation(using: .png, properties: [:])!
}

let files = FileManager.default
let set = files.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).iconset")
try files.createDirectory(at: set, withIntermediateDirectories: true)
// Tanpa 16 dan 32: bentuknya tidak pas di piksel sekecil itu, dan macOS lalu memberinya bingkai.
for size in [128, 256, 512] {
    try png(size).write(to: set.appendingPathComponent("icon_\(size)x\(size).png"))
    try png(size * 2).write(to: set.appendingPathComponent("icon_\(size)x\(size)@2x.png"))
}
let iconutil = try Process.run(
    URL(fileURLWithPath: "/usr/bin/iconutil"),
    arguments: ["--convert", "icns", "--output", "icon.icns", set.path])
iconutil.waitUntilExit()
try files.removeItem(at: set)
exit(iconutil.terminationStatus)
