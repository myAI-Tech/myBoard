// make-icons.swift: draws the app icons, "my" in the keys' own font on a keycap.
//
//   swift shells/icon/make-icons.swift        (on a Mac, from the repo root)
//
// Writes the PNGs into the iPhone and Mac apps' asset catalogs. Run it again after changing
// the colours below; they're the default theme's (style/themes/default.toml).
//
//   dark:   the theme's keycap (cap) with its legend colour, as the keys look
//   light:  the same, turned round: a light cap with the dark cap colour for the letters
//   tinted: white letters on black; iOS tints it to the person's chosen colour
//
// The keys draw their legends in the system font (SF Pro), so the icon does too.

import AppKit

let cap = NSColor(srgbRed: 0x1c / 255, green: 0x1c / 255, blue: 0x1f / 255, alpha: 1)    // cap
let legend = NSColor(srgbRed: 0xdb / 255, green: 0xdb / 255, blue: 0xe0 / 255, alpha: 1) // legend
let lightCap = NSColor(srgbRed: 0xe9 / 255, green: 0xe9 / 255, blue: 0xee / 255, alpha: 1)

/// One square icon, `size` pixels: `ink` letters on `paper`. iPhone icons fill the square
/// (iOS rounds the corners itself); Mac icons (`mac`) draw their own rounded square, inset as
/// Apple's Mac icon grid has it (824 of 1024, corners 185), on a clear background.
func icon(size: Int, paper: NSColor, ink: NSColor, mac: Bool = false) -> Data {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let s = CGFloat(size)
    paper.setFill()
    if mac {
        let inset = s * 100 / 1024, corner = s * 185 / 1024
        NSBezierPath(roundedRect: NSRect(x: inset, y: inset, width: s - 2 * inset, height: s - 2 * inset),
                     xRadius: corner, yRadius: corner).fill()
    } else {
        NSRect(x: 0, y: 0, width: s, height: s).fill()
    }
    // Letters a little smaller inside the Mac's smaller square.
    let letters = mac ? s * 0.38 : s * 0.46
    let text = NSAttributedString(string: "my", attributes: [
        .font: NSFont.systemFont(ofSize: letters, weight: .medium),
        .foregroundColor: ink,
    ])
    // Centred on the letters' own outline (x-height and descender), not the line box.
    let bounds = text.boundingRect(with: .zero, options: [.usesLineFragmentOrigin, .usesDeviceMetrics])
    text.draw(at: NSPoint(x: (s - bounds.width) / 2 - bounds.minX, y: (s - bounds.height) / 2 - bounds.minY))
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

func write(_ data: Data, _ path: String) {
    try! data.write(to: URL(fileURLWithPath: path))
    print("wrote", path)
}

// iPhone and iPad: one 1024 px icon in each appearance.
let ios = "shells/ios/App/Assets.xcassets/AppIcon.appiconset/"
write(icon(size: 1024, paper: lightCap, ink: cap), ios + "icon-light.png")
write(icon(size: 1024, paper: cap, ink: legend), ios + "icon-dark.png")
write(icon(size: 1024, paper: .black, ink: .white), ios + "icon-tinted.png")

// Mac: every size the Finder and Settings ask for, dark (the keys' own look).
let mac = "shells/macos/App/Assets.xcassets/AppIcon.appiconset/"
for size in [16, 32, 64, 128, 256, 512, 1024] {
    write(icon(size: size, paper: cap, ink: legend, mac: true), mac + "icon-\(size).png")
}
