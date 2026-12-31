// Zeichnet das App-Icon und schreibt alle Größen in einen .iconset-Ordner.
// Aufruf über scripts/icon.sh.

import CoreGraphics
import Foundation
import ImageIO

func color(_ hex: UInt32) -> CGColor {
    CGColor(
        srgbRed: CGFloat(hex >> 16 & 0xff) / 255, green: CGFloat(hex >> 8 & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255, alpha: 1)
}

/// Alle Maße gelten für eine Fläche von 1024 × 1024, Ursprung unten links.
func draw(_ pixels: Int) -> CGImage {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let ctx = CGContext(
        data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
        space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let scale = CGFloat(pixels) / 1024
    ctx.scaleBy(x: scale, y: scale)

    // Klein werden feine Linien unlesbar: weniger Rand, dickere Striche. Bei 16
    // Pixeln (64 Einheiten je Pixel) liegt außerdem alles auf dem Pixelraster.
    let small = pixels <= 32
    let tiny = pixels <= 16
    func pick(_ normal: CGFloat, _ small32: CGFloat, _ tiny16: CGFloat) -> CGFloat {
        tiny ? tiny16 : small ? small32 : normal
    }

    // Rastervorgabe von macOS: 824 Punkte Fläche mit 100 Punkten Rand.
    let margin = pick(100, 100, 64)
    let tile = CGPath(
        roundedRect: CGRect(x: 0, y: 0, width: 1024, height: 1024).insetBy(dx: margin, dy: margin),
        cornerWidth: 185, cornerHeight: 185, transform: nil)
    if !small {
        ctx.saveGState()
        // Schatten rechnen in Pixeln, die Skalierung gilt für sie nicht.
        ctx.setShadow(
            offset: CGSize(width: 0, height: -10 * scale), blur: 24 * scale,
            color: CGColor(gray: 0, alpha: 0.3))
        ctx.addPath(tile)
        ctx.setFillColor(color(0x15464c))
        ctx.fillPath()
        ctx.restoreGState()
    }
    ctx.saveGState()
    ctx.addPath(tile)
    ctx.clip()
    let gradient = CGGradient(
        colorsSpace: space, colors: [color(0x1f7a78), color(0x123a46)] as CFArray,
        locations: [0, 1])!
    ctx.drawLinearGradient(
        gradient, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 100),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
    ctx.restoreGState()

    // Auswahlrahmen: drei Eckmarken, durch die offene vierte Ecke führt der Pfeil.
    let left: CGFloat = pick(270, 256, 224)
    let right: CGFloat = pick(690, 704, 672)
    let bottom: CGFloat = 1024 - right
    let top: CGFloat = 1024 - left
    let arm: CGFloat = pick(130, 160, 128)
    ctx.setLineCap(tiny ? .square : .round)
    ctx.setLineJoin(.round)
    ctx.setLineWidth(pick(52, 84, 64))
    ctx.setStrokeColor(color(0xffffff))
    for (x, y, dx, dy) in [
        (left, top, arm, -arm), (right, top, -arm, -arm), (left, bottom, arm, arm),
    ] {
        ctx.move(to: CGPoint(x: x + dx, y: y))
        ctx.addLine(to: CGPoint(x: x, y: y))
        ctx.addLine(to: CGPoint(x: x, y: y + dy))
    }
    ctx.strokePath()

    let tip = CGPoint(x: pick(770, 776, 800), y: pick(254, 248, 224))
    let head: CGFloat = pick(210, 240, 224)
    ctx.setLineWidth(pick(65, 105, 96))
    ctx.setStrokeColor(color(0xffb454))
    ctx.move(to: CGPoint(x: 480, y: 544))
    ctx.addLine(to: tip)
    ctx.move(to: CGPoint(x: tip.x - head, y: tip.y))
    ctx.addLine(to: tip)
    ctx.addLine(to: CGPoint(x: tip.x, y: tip.y + head))
    ctx.strokePath()
    return ctx.makeImage()!
}

guard CommandLine.arguments.count == 2 else {
    FileHandle.standardError.write(Data("Aufruf: icon.swift <ordner.iconset>\n".utf8))
    exit(2)
}
let folder = URL(fileURLWithPath: CommandLine.arguments[1])
for points in [16, 32, 128, 256, 512] {
    for factor in [1, 2] {
        let suffix = factor == 2 ? "@2x" : ""
        let url = folder.appendingPathComponent("icon_\(points)x\(points)\(suffix).png")
        guard
            let file = CGImageDestinationCreateWithURL(
                url as CFURL, "public.png" as CFString, 1, nil)
        else { fatalError("\(url.path) lässt sich nicht anlegen") }
        CGImageDestinationAddImage(file, draw(points * factor), nil)
        guard CGImageDestinationFinalize(file) else {
            fatalError("\(url.path) lässt sich nicht schreiben")
        }
    }
}
