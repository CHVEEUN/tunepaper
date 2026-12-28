import AppKit

/// Works out how bright a blurred album cover is, then darkens (or lightens) only as much as the text needs.
/// Uses the same layout and filters as background.html. Change both together.
struct Look {
    typealias RGB = SIMD3<Double>
    static let n = 32
    static let darkGlass = RGB(14, 19, 27) / 255, lightGlass = RGB(250, 248, 244) / 255
    static let lightInk = RGB(255, 255, 255) / 255, darkInk = RGB(20, 22, 26) / 255
    static let dim = 0.78          // opacity of dimmed text; same value in stage.html and controls.html
    static let cardDim = 0.88      // dimmed text on cards; same value as --dim in panel.html
    var light = true               // is the text on the cards white?
    var glass = 0.42, center = 0.4, right = 0.3
    var fill = darkGlass           // card fill, lightly tinted with the background behind it
    static let maxLight = 0.22     // use dark cards when light ones would need a stronger fill than this (the background is not evenly bright)

    // MARK: Colour maths
    static func lum(_ c: RGB) -> Double {
        func l(_ v: Double) -> Double { v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
        return 0.2126 * l(c.x) + 0.7152 * l(c.y) + 0.0722 * l(c.z)
    }
    static func contrast(_ a: RGB, _ b: RGB) -> Double {
        let x = lum(a), y = lum(b)
        return (max(x, y) + 0.05) / (min(x, y) + 0.05)
    }
    static func mix(_ under: RGB, _ over: RGB, _ a: Double) -> RGB { under * (1 - a) + over * a }

    // MARK: Cover
    static func thumbnail(_ data: Data, size: Int = 96) -> Data? {
        guard let src = NSBitmapImageRep(data: data)?.cgImage, let c = context(size) else { return nil }
        c.interpolationQuality = .high
        c.draw(src, in: CGRect(x: 0, y: 0, width: size, height: size))
        return c.makeImage().flatMap { NSBitmapImageRep(cgImage: $0).representation(using: .png, properties: [:]) }
    }
    static func context(_ size: Int) -> CGContext? {
        CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: size * 4,
                  space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    }
    static func average(_ data: Data) -> NSColor? {
        guard let img = NSBitmapImageRep(data: data)?.cgImage, let c = context(1) else { return nil }
        c.interpolationQuality = .high; c.draw(img, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        guard let p = c.data?.assumingMemoryBound(to: UInt8.self) else { return nil }
        return NSColor(srgbRed: Double(p[0]) / 255, green: Double(p[1]) / 255, blue: Double(p[2]) / 255, alpha: 1)
    }
    static func grid(_ data: Data) -> [RGB]? {
        guard let img = NSBitmapImageRep(data: data)?.cgImage, let c = context(n) else { return nil }
        c.interpolationQuality = .high
        c.draw(img, in: CGRect(x: 0, y: 0, width: n, height: n))
        guard let p = c.data?.assumingMemoryBound(to: UInt8.self) else { return nil }
        return (0..<n * n).map { RGB(Double(p[$0 * 4]), Double(p[$0 * 4 + 1]), Double(p[$0 * 4 + 2])) / 255 }
    }

    /// The blurred cover colour at a point on screen (from the top left), before darkening.
    static func color(_ g: [RGB], _ x: Double, _ y: Double, _ size: CGSize, calm: Bool) -> RGB {
        let w = size.width, h = size.height, s = max(w, h) * 1.24
        let u = (x + (s - w) / 2) / s * Double(n) - 0.5, v = (y + (s - h) / 2) / s * Double(n) - 0.5
        let sigma = 70 / s * Double(n)
        var sum = RGB.zero, total = 0.0
        for j in 0..<n { for i in 0..<n {
            let d = (pow(Double(i) - u, 2) + pow(Double(j) - v, 2)) / (2 * sigma * sigma)
            if d > 8 { continue }
            let k = exp(-d); sum += g[j * n + i] * k; total += k
        } }
        var c = sum / total
        let gray = RGB(repeating: 0.213 * c.x + 0.715 * c.y + 0.072 * c.z), sat = calm ? 0.65 : 1.1
        c = gray + (c - gray) * sat
        if calm { c *= 0.72 }
        return c.clamped(lowerBound: .zero, upperBound: .one)
    }

    /// A dark overlay that only changes horizontally. To avoid a visible edge, it runs from the screen edge to the centre text and on to the other edge along curves that start and end flat.
    struct Zones { var cards: ClosedRange<Double>, stage: ClosedRange<Double>, width: Double, iconsRight: Bool
        var mid: Double { (stage.lowerBound + stage.upperBound) / 2 }
        /// The width used by small text (song title, time, progress bar)
        var text: ClosedRange<Double> { max(stage.lowerBound, mid - 260)...min(stage.upperBound, mid + 260) }
    }
    static func stops(_ z: Zones, center: Double, right: Double) -> [(x: Double, a: Double)] {
        func ease(_ x0: Double, _ a0: Double, _ x1: Double, _ a1: Double) -> [(x: Double, a: Double)] {
            (0...24).map { let t = Double($0) / 24; return (x0 + (x1 - x0) * t, a0 + (a1 - a0) * t * t * (3 - 2 * t)) }
        }
        // With icons, it changes only up to the inner edge of the outermost icon column and stays even after that.
        let far = z.iconsRight && right > 0 ? max(z.width - 110, z.text.upperBound + 1) : z.width
        return ease(0, 0, z.text.lowerBound, center) + ease(z.text.upperBound, center, far, right) + [(z.width, right)]
    }
    static func shade(_ s: [(x: Double, a: Double)], _ x: Double) -> Double {
        guard let i = s.firstIndex(where: { $0.x >= x }), i > 0 else { return s.first?.a ?? 0 }
        let a = s[i - 1], b = s[i]
        return b.x == a.x ? b.a : a.a + (b.a - a.a) * (x - a.x) / (b.x - a.x)
    }

    static func solve(_ g: [RGB], _ size: CGSize, _ z: Zones, calm: Bool) -> Look {
        func points(_ r: ClosedRange<Double>) -> [(x: Double, c: RGB)] {
            stride(from: 0.0, through: 1, by: 0.125).flatMap { i in stride(from: 0.03, through: 0.97, by: 0.094).map { j in
                let x = r.lowerBound + (r.upperBound - r.lowerBound) * i
                return (x, color(g, x, size.height * j, size, calm: calm))
            } }
        }
        func wideRows(_ rows: ClosedRange<Double>) -> [(x: Double, c: RGB)] {
            stride(from: z.stage.lowerBound + 6, through: z.stage.upperBound - 6, by: 24).flatMap { x in stride(from: rows.lowerBound, through: rows.upperBound, by: 0.04).map { (x, color(g, x, size.height * $0, size, calm: calm)) } }
        }
        func least(_ from: Double, _ to: Double, _ ok: (Double) -> Bool) -> Double {
            stride(from: from, through: to, by: 0.02).first(where: ok) ?? to
        }
        var l = Look()
        // macOS adds a shadow to icon names, so aim for 3:1.
        let icons = points(max(z.width - 230, z.stage.upperBound)...z.width)
        l.right = z.iconsRight ? least(0, 0.6) { a in icons.allSatisfy { contrast(lightInk, mix($0.c, .zero, a)) >= 3 } } : 0
        let small = points(z.text), wide = points(z.stage)
        // Small text gets 4.5:1 even when dimmed (4.8 to allow for error); the large weekday gets 3:1.
        l.center = least(0, 0.7) { a in
            let s = stops(z, center: a, right: l.right)
            return small.allSatisfy { let b = mix($0.c, .zero, a); return contrast(mix(b, lightInk, dim), b) >= 4.8 }
                && wide.allSatisfy { contrast(lightInk, mix($0.c, .zero, shade(s, $0.x))) >= 3 }
        }
        // Cards leave the background alone and rely on their own fill for readable text.
        let s = stops(z, center: l.center, right: l.right), under = points(z.cards).map { mix($0.c, .zero, shade(s, $0.x)) }
        func need(_ fill: RGB, _ ink: RGB, _ from: Double) -> Double {
            least(from, 0.9) { a in under.allSatisfy { let b = mix($0, fill, a); return contrast(mix(b, ink, cardDim), b) >= 4.8 } }
        }
        let dark = tint(under, dark: true), pale = tint(under, dark: false)
        let white = need(dark, lightInk, 0.12), black = need(pale, darkInk, 0.10)
        l.light = black > maxLight || white <= black
        l.glass = l.light ? white : black
        l.fill = l.light ? dark : pale
        return l
    }

    /// A fill tinted with the average colour behind the cards. Stays near the base colour on dark backgrounds, where hue is unreliable.
    static func tint(_ cs: [RGB], dark: Bool) -> RGB {
        let c = cs.reduce(.zero, +) / Double(max(cs.count, 1)), top = c.max(), base = dark ? darkGlass : lightGlass
        guard top > 0.02 else { return base }
        return mix(base, c / top * (dark ? 0.13 : 1), (dark ? 0.8 : 0.45) * min(1, top / 0.4))
    }
}
