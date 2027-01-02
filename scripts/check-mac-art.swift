// Check the packaged Finder and menu-bar artwork after the ICNS round trip.
import AppKit

func check(_ file: URL, pixels: Int, template: Bool = false) throws {
    let data = try Data(contentsOf: file)
    guard let image = NSBitmapImageRep(data: data),
          image.pixelsWide == pixels, image.pixelsHigh == pixels else {
        fatalError("Unexpected size for \(file.lastPathComponent)")
    }
    // A PNG with the right dimensions may still contain only a clipped corner.
    var visible = 0
    var white = 0
    for i in 0..<pixels {
        let color = image.colorAt(x: i, y: pixels * 2 / 5)!.usingColorSpace(.deviceRGB)!
        if color.alphaComponent > 0.4 {
            visible += 1
            if color.redComponent > 0.6 { white += 1 }
        }
        precondition(image.colorAt(x: 0, y: i)!.alphaComponent == 0, "Clipped \(file)")
        precondition(image.colorAt(x: pixels - 1, y: i)!.alphaComponent == 0, "Clipped \(file)")
    }
    precondition(visible > 0 && (template || white > 0), "Empty mark in \(file)")
}

let icons = URL(fileURLWithPath: CommandLine.arguments[1])
let bundle = URL(fileURLWithPath: CommandLine.arguments[2])
for (suffix, scale) in [("", 1), ("@2x", 2)] {
    for size in [16, 32, 128, 256, 512] {
        let name = "icon_\(size)x\(size)\(suffix).png"
        try check(icons.appendingPathComponent(name), pixels: size * scale)
    }
    let status = "FeintStatusTemplate\(suffix).png"
    try check(bundle.appendingPathComponent(status), pixels: 20 * scale, template: true)
}
