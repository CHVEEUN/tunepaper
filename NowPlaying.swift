import AppKit
import CryptoKit
import ImageIO

/// What an app other than Spotify (such as YouTube in a browser) reports to the macOS "Now Playing" service.
struct Track: Equatable {
    var app = "", pid = 0
    var title = "", artist = "", album = ""
    var playing = false
    var durationMs = 0.0, elapsedMs = 0.0, stampMs = 0.0, rate = 1.0
    var cover = "", coverKey = ""
    var commands: Set<Int>? = nil          // nil: unknown, allow everything

    func position(_ now: Date = Date()) -> Double {
        var p = elapsedMs
        if playing, stampMs > 0 { p += max(0, now.timeIntervalSince1970 * 1000 - stampMs) * rate }
        return durationMs > 0 ? min(max(p, 0), durationMs) : max(p, 0)
    }
    func can(_ ids: Int...) -> Bool { commands.map { c in ids.contains { c.contains($0) } } ?? true }
    var message: [String: Any] {
        ["type": "music", "source": "other", "state": playing ? "playing" : "paused", "name": title, "artist": artist, "album": album,
         "artwork": cover, "duration": Int(durationMs), "position": Int(position()), "rate": rate,
         "can": ["prev": can(5), "toggle": playing ? can(1, 2) : can(0, 2), "next": can(4), "seek": durationMs > 0 && can(24)]]
    }
}

/// Chooses which app to show: Spotify if playing, then another app if playing, then whichever played last.
struct Sources {
    enum Kind { case spotify, other }
    var spotify: [String: Any] = [:], other: Track?
    var recent = Kind.spotify
    var spotifyPaused: Date?, otherPaused: Date?, gap: Date?

    mutating func set(spotify m: [String: Any], now: Date = Date()) {
        let s = m["state"] as? String
        // Spotify can report nothing for a moment, such as while moving playback to another device. Keep the song until that lasts 3 seconds.
        if s == "stopped", ["playing", "paused"].contains(spotify["state"] as? String) {
            if gap == nil { gap = now }
            if now.timeIntervalSince(gap!) < 3 { return }
        } else if s != "stopped" { gap = nil }
        spotify = m
        if s != "paused" { spotifyPaused = nil } else if spotifyPaused == nil { spotifyPaused = now }
    }
    mutating func set(other t: Track?, now: Date = Date()) {
        other = t
        if t == nil || t!.playing { otherPaused = nil } else if otherPaused == nil { otherPaused = now }
    }
    mutating func pick() -> Kind {
        let s = spotify["state"] as? String
        if s == "playing" { recent = .spotify; return .spotify }
        if let o = other, o.playing { recent = .other; return .other }
        if other != nil, recent == .other || s != "paused" { return .other }
        return .spotify
    }
    /// Is it playing, or paused for less than 5 minutes?
    func live(_ k: Kind, now: Date = Date()) -> Bool {
        let playing = k == .spotify ? spotify["state"] as? String == "playing" : other?.playing == true
        return playing || (k == .spotify ? spotifyPaused : otherPaused).map { now.timeIntervalSince($0) < 300 } ?? false
    }
}

/// Checks a cover, crops it to a square and encodes it again. Received bytes never go straight to the page.
enum Cover {
    static func dataURL(_ base64: String) -> String {
        guard base64.utf8.count < 28_000_000, let d = Data(base64Encoded: base64), let img = square(d) else { return "" }
        return encode(img) ?? ""
    }
    static func encode(_ img: CGImage) -> String? {
        NSBitmapImageRep(cgImage: img).representation(using: .jpeg, properties: [.compressionFactor: 0.86]).map { "data:image/jpeg;base64," + $0.base64EncodedString() }
    }
    static func image(_ dataURL: String) -> CGImage? {
        guard let i = dataURL.firstIndex(of: ","), let d = Data(base64Encoded: String(dataURL[dataURL.index(after: i)...])) else { return nil }
        return NSBitmapImageRep(data: d)?.cgImage
    }
    static func same(_ a: CGImage, _ b: CGImage, within limit: Double = 22) -> Bool {
        let n = 12
        func px(_ i: CGImage) -> [Double]? {
            guard let c = context(n, n) else { return nil }
            c.interpolationQuality = .high; c.draw(i, in: CGRect(x: 0, y: 0, width: n, height: n))
            guard let p = c.data?.assumingMemoryBound(to: UInt8.self) else { return nil }
            return (0..<n * n * 4).filter { $0 % 4 != 3 }.map { Double(p[$0]) }
        }
        guard let x = px(a), let y = px(b) else { return false }
        return zip(x, y).reduce(0) { $0 + abs($1.0 - $1.1) } / Double(x.count) < limit
    }
    static func square(_ d: Data, side: Int = 640) -> CGImage? {
        guard let src = CGImageSourceCreateWithData(d as CFData, nil), let type = CGImageSourceGetType(src) as String?,
              ["public.jpeg", "public.png", "org.webmproject.webp", "public.tiff", "public.heic", "com.compuserve.gif", "com.microsoft.bmp"].contains(type),
              let p = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any],
              let pw = p[kCGImagePropertyPixelWidth] as? Int, let ph = p[kCGImagePropertyPixelHeight] as? Int,
              pw > 15, ph > 15, pw <= 10_000, ph <= 10_000,
              let img = CGImageSourceCreateThumbnailAtIndex(src, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: 1600] as CFDictionary) else { return nil }
        var r = CGRect(x: 0, y: 0, width: img.width, height: img.height)
        // A black border on a square cover may be part of the art, so trim bars only on clearly wide or tall images.
        if max(r.width, r.height) / min(r.width, r.height) > 1.1 { r = trimmed(img) }
        let s = min(r.width, r.height)
        guard let c = img.cropping(to: CGRect(x: (r.midX - s / 2).rounded(), y: (r.midY - s / 2).rounded(), width: s, height: s)),
              let g = context(min(side, Int(s)), min(side, Int(s))) else { return nil }
        g.interpolationQuality = .high
        g.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: 1)); g.fill(CGRect(x: 0, y: 0, width: g.width, height: g.height))
        g.draw(c, in: CGRect(x: 0, y: 0, width: g.width, height: g.height))
        return g.makeImage()
    }
    static func context(_ w: Int, _ h: Int) -> CGContext? {
        CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    }
    /// The area without black bars of equal thickness on opposite sides. If only one side is dark, it is part of the picture.
    static func trimmed(_ img: CGImage) -> CGRect {
        let full = CGRect(x: 0, y: 0, width: img.width, height: img.height), n = 200
        guard let g = context(n, n) else { return full }
        g.draw(img, in: CGRect(x: 0, y: 0, width: n, height: n))
        guard let px = g.data?.assumingMemoryBound(to: UInt8.self) else { return full }
        func dark(_ i: Int, row: Bool) -> Bool {
            var bad = 0
            for j in 0..<n {
                let o = (row ? i * n + j : j * n + i) * 4
                if max(px[o], px[o + 1], px[o + 2]) > 24 { bad += 1 }
            }
            return bad <= n / 50
        }
        func bar(row: Bool) -> CGFloat {
            let a = (0..<n / 2).first { !dark($0, row: row) } ?? 0, b = (0..<n / 2).first { !dark(n - 1 - $0, row: row) } ?? 0
            guard min(a, b) >= 4, abs(a - b) <= 4, max(a, b) <= n * 3 / 10 else { return 0 }
            return CGFloat(max(a, b) + 1) / CGFloat(n)      // include the blurred line at the edge
        }
        return full.insetBy(dx: bar(row: false) * full.width, dy: bar(row: true) * full.height)
    }
}

/// Reads the mediaremote-adapter stream to learn which app is playing (see vendor/).
/// Does not restart after a failure; only Spotify works from then on.
final class NowPlaying {
    var onChange: ((Track?) -> Void)?
    private(set) var failed = false
    private let command: [String]
    private let queue = DispatchQueue(label: "nowplaying")
    private var process: Process?, keepAlive: Pipe?
    private var buffer = Data(), state: [String: Any] = [:], last: Track?
    private var rawCover = 0, cover = "", coverKey = "", coverSong = ""

    init(command: [String]) { self.command = command }
    static func bundled() -> NowPlaying? {
        guard let script = Bundle.main.path(forResource: "mediaremote-adapter", ofType: "pl"), let dir = Bundle.main.privateFrameworksPath else { return nil }
        return NowPlaying(command: ["/usr/bin/perl", script, dir + "/MediaRemoteAdapter.framework"])
    }

    /// However the app ends, sh stops the adapter once its standard input closes.
    private static let guardian = #""$@" </dev/null & p=$!; exec >/dev/null; read -r _; kill $p 2>/dev/null; sleep 1; kill -9 $p 2>/dev/null"#

    private func make(_ path: String, _ args: [String]) -> Process {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: path); p.arguments = args
        p.environment = ProcessInfo.processInfo.environment.filter { ["HOME", "USER", "TMPDIR", "LANG"].contains($0.key) }.merging(["PATH": "/usr/bin:/bin"]) { $1 }
        p.standardError = FileHandle.nullDevice
        return p
    }
    func start() {
        let p = make("/bin/sh", ["-c", Self.guardian, "sh"] + command + ["stream", "--micros", "--debounce=150"])
        let input = Pipe(), output = Pipe()
        p.standardInput = input; p.standardOutput = output
        output.fileHandleForReading.readabilityHandler = { [weak self] h in
            let d = h.availableData
            if d.isEmpty { h.readabilityHandler = nil }
            self?.queue.async { d.isEmpty ? self?.fail() : self?.receive(d) }
        }
        do { try p.run() } catch { output.fileHandleForReading.readabilityHandler = nil; return queue.async { self.fail() } }
        process = p; keepAlive = input
    }
    func stop() { try? keepAlive?.fileHandleForWriting.close(); keepAlive = nil }

    private func fail() {
        guard !failed else { return }
        failed = true; buffer = Data(); state = [:]
        NSLog("Cannot read what other apps are playing. Showing Spotify only.")
        DispatchQueue.main.async { self.stop(); self.onChange?(nil) }
    }
    private func receive(_ d: Data) {
        guard !failed else { return }
        buffer.append(d)
        while let i = buffer.firstIndex(of: 10) {
            let line = buffer.subdata(in: buffer.startIndex..<i)
            buffer.removeSubrange(buffer.startIndex...i)
            apply(line)
        }
        if buffer.count > 40_000_000 { fail() }
    }
    private func apply(_ line: Data) {
        guard let o = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any], o["type"] as? String == "data",
              let payload = o["payload"] as? [String: Any] else { return }
        if o["diff"] as? Bool == true {
            for (k, v) in payload { if v is NSNull { state[k] = nil } else { state[k] = v } }
        } else { state = payload }
        let t = track()
        guard t != last else { return }
        last = t
        DispatchQueue.main.async { self.onChange?(t) }
    }
    private func track() -> Track? {
        func text(_ k: String) -> String { String((state[k] as? String ?? "").prefix(300)) }
        func ms(_ k: String) -> Double { let v = (state[k] as? NSNumber)?.doubleValue ?? 0; return v.isFinite && v > 0 && v < 1e18 ? v / 1000 : 0 }
        var t = Track()
        t.app = text("bundleIdentifier")
        let parent = text("parentApplicationBundleIdentifier")      // Safari plays media in a helper process
        if !parent.isEmpty { t.app = parent }
        t.title = text("title")
        // Spotify is handled through AppleScript.
        guard !t.title.isEmpty, t.app != "com.spotify.client", let playing = state["playing"] as? Bool else { return nil }
        t.pid = (state["processIdentifier"] as? NSNumber)?.intValue ?? 0
        t.artist = text("artist"); t.album = text("album"); t.playing = playing
        t.durationMs = ms("durationMicros"); t.elapsedMs = ms("elapsedTimeMicros"); t.stampMs = ms("timestampEpochMicros")
        if t.durationMs > 360_000_000 { t.durationMs = 0 }      // endless, such as a live stream
        if let r = (state["playbackRate"] as? NSNumber)?.doubleValue, r > 0, r <= 16 { t.rate = r }
        t.commands = (state["supportedCommands"] as? [[String: Any]]).map { l in
            Set(l.filter { $0["enabled"] as? Bool != false }.compactMap { ($0["id"] as? NSNumber)?.intValue })
        }
        // Keep the cover during a song, so the same picture encoded again or a cover that briefly goes missing changes nothing on screen.
        let song = [t.app, t.title, t.artist].joined(separator: "\n"), sameSong = song == coverSong
        if let b = state["artworkData"] as? String, !b.isEmpty {
            if b.hashValue != rawCover || coverKey.isEmpty {
                rawCover = b.hashValue
                let new = Cover.dataURL(b)
                if let x = Cover.image(cover), let y = Cover.image(new), sameSong, y.width <= x.width, Cover.same(x, y, within: 8) {} else {
                    cover = new
                    coverKey = cover.isEmpty ? "" : "np:" + SHA256.hash(data: Data(cover.utf8)).prefix(12).map { String(format: "%02x", $0) }.joined()
                }
            }
        } else if !sameSong { rawCover = 0; cover = ""; coverKey = "" }
        coverSong = song
        t.cover = cover; t.coverKey = coverKey
        return t
    }

    /// Sends a command to the app registered as now playing. The adapter rejects unsupported commands.
    func send(_ id: Int) { once(["send", "\(id)"]) }
    func seek(ms: Int) { once(["seek", "\(max(0, ms) * 1000)"]) }
    private func once(_ args: [String]) {
        guard !failed else { return }
        let p = make(command[0], Array(command.dropFirst()) + args)
        p.standardOutput = FileHandle.nullDevice; p.standardInput = FileHandle.nullDevice
        try? p.run()
    }
}
