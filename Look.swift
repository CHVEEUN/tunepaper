import AppKit

/// Works out how bright a blurred album cover is, then darkens (or lightens) only as much as the text needs.
/// Uses the same layout and filters as background.html. Change both together.
struct Look {
    typealias RGB = SIMD3<Double>
    static let n = 32
    static let darkGlass = RGB(14, 19, 27) / 255, lightGlass = RGB(250, 248, 244) / 255
    static let lightInk = RGB(255, 255, 255) / 255, darkInk = RGB(20, 22, 26) / 255
    static let accent = RGB(255, 179, 138) / 255, darkAccent = RGB(143, 58, 12) / 255      // same as --now in the pages
    static let dim = 0.78          // opacity of dimmed text; same value in stage.html and controls.html
    static let cardDim = 0.88      // dimmed text on cards; same value as --dim in panel.html
    var light = true               // white text on everything, or dark text on everything
    var veil = 0.4                 // strength of the even overlay on every display: black under white text, white under dark text
    var ink = lightInk
    var glass = 0.42
    var fill = darkGlass           // card fill, lightly tinted with the background behind it
    static let fine = 0.3          // keep white text while it needs no stronger overlay than this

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
    static func color(_ g: [RGB], _ x: Double, _ y: Double, _ size: CGSize, calm: Bool, bright: Bool = false) -> RGB {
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
        if calm && !bright { c *= 0.72 }
        return c.clamped(lowerBound: .zero, upperBound: .one)
    }

    struct Zones { var cards: ClosedRange<Double>, stage: ClosedRange<Double>, width: Double, iconsRight: Bool
        var mid: Double { (stage.lowerBound + stage.upperBound) / 2 }
        /// The width used by small text (song title, time, progress bar)
        var text: ClosedRange<Double> { max(stage.lowerBound, mid - 260)...min(stage.upperBound, mid + 260) }
    }

    static func solve(_ g: [RGB], _ size: CGSize, _ z: Zones, calm: Bool) -> Look {
        func points(_ r: ClosedRange<Double>, _ calm: Bool, _ bright: Bool) -> [RGB] {
            stride(from: 0.0, through: 1, by: 0.0625).flatMap { i in stride(from: 0.03, through: 0.97, by: 0.047).map { j in
                color(g, r.lowerBound + (r.upperBound - r.lowerBound) * i, size.height * j, size, calm: calm, bright: bright)
            } }
        }
        func least(_ from: Double, _ to: Double, _ ok: (Double) -> Bool) -> Double {
            stride(from: from, through: to, by: 0.02).first(where: ok) ?? to
        }
        /// The weakest even overlay that makes the text readable: 4.5:1 for small dimmed text (a little more to allow for error), 3:1 for the large weekday and date.
        func veil(light: Bool, calm: Bool) -> (a: Double, ink: RGB) {
            let small = points(z.text, calm, !light), wide = points(z.stage, calm, !light), over: RGB = light ? .zero : .one
            let ink = light ? lightInk : shadeOfInk(small)
            // macOS always draws icon names in white with a shadow, so white text also looks after them a little.
            let icons = light && z.iconsRight ? points(max(z.width - 230, z.stage.upperBound)...z.width, calm, false) : []
            return (least(0, 0.8) { a in
                small.allSatisfy { let b = mix($0, over, a); return contrast(mix(b, ink, dim), b) >= (light ? 4.8 : 5.2) }
                    && wide.allSatisfy { contrast(ink, mix($0, over, a)) >= 3 } && icons.allSatisfy { contrast(ink, mix($0, over, a)) >= 2 }
            }, ink)
        }
        var l = Look()
        // Chosen from the cover at full brightness, so the same album keeps its version when the music stops.
        let white = veil(light: true, calm: false).a
        l.light = white <= fine || veil(light: false, calm: false).a >= white - 0.04
        (l.veil, l.ink) = veil(light: l.light, calm: calm)
        // Cards leave the background alone and rely on their own fill for readable text.
        let under = points(z.cards, calm, !l.light).map { mix($0, l.light ? .zero : .one, l.veil) }
        l.fill = tint(under, dark: l.light)
        l.glass = least(l.light ? 0.12 : 0.10, 0.9) { a in under.allSatisfy { let b = mix($0, l.fill, a); return contrast(mix(b, l.ink, cardDim), b) >= 4.8 && contrast(l.light ? accent : darkAccent, b) >= 3.3 } }
        return l
    }
    /// Dark text with a hint of the album's colour.
    static func shadeOfInk(_ cs: [RGB]) -> RGB {
        let c = cs.reduce(.zero, +) / Double(max(cs.count, 1)), gray = RGB(repeating: (c.x + c.y + c.z) / 3)
        return (darkInk + (c - gray) * 0.25).clamped(lowerBound: RGB(repeating: 0.03), upperBound: RGB(repeating: 0.17))
    }

    /// A fill tinted with the average colour behind the cards. Stays near the base colour on dark backgrounds, where hue is unreliable.
    static func tint(_ cs: [RGB], dark: Bool) -> RGB {
        let c = cs.reduce(.zero, +) / Double(max(cs.count, 1)), top = c.max(), base = dark ? darkGlass : lightGlass
        guard top > 0.02 else { return base }
        return mix(base, c / top * (dark ? 0.13 : 1), (dark ? 0.8 : 0.45) * min(1, top / 0.4))
    }

    /// Runs in the pages with text and changes their colours together with the 2-second background change.
    /// The colour variables change once, while the text is faded out halfway: WebKit keeps some memory for every change of a variable, and repainting text costs CPU.
    static let script = """
    const look=(()=>{
     const root=document.documentElement,quiet=()=>document.hidden||matchMedia('(prefers-reduced-motion:reduce)').matches;
     let shown,timer;
     return m=>{clearTimeout(timer);const first=!shown,flip=!first&&shown.light!==m.light;
      const put=()=>{if(shown?.ink!==''+m.ink)root.style.setProperty('--ink',`rgb(${m.ink})`);if(shown?.light!==m.light)root.style.setProperty('--d',m.light?'0%':'100%');shown={light:m.light,ink:''+m.ink}};
      document.querySelectorAll('.card').forEach(e=>{e.style.transition=first||quiet()?'none':'background-color 2s ease-in-out';e.style.backgroundColor=`rgba(${m.fill},${m.glass})`});
      if(first||quiet())return put();
      if(flip)document.querySelectorAll('.fade').forEach(e=>e.animate([{},{opacity:0,offset:.5},{}],{delay:600,duration:800,easing:'ease-in-out'}));
      timer=setTimeout(put,1000)}})();
    """
}
