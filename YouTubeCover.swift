import AppKit

/// Browsers hand macOS a tiny YouTube cover. This finds the video ID of the playing tab and loads YouTube's larger thumbnail.
/// AppleScript filters out tabs that are not YouTube videos. Addresses and titles are never stored or logged.
final class YouTubeCover {
    static let small = 400          // only look when the short side of the cover is smaller than this
    private static let chromium: Set = ["com.google.Chrome", "com.microsoft.edgemac", "com.brave.Browser", "com.vivaldi.Vivaldi", "company.thebrowser.Browser"]
    private static let safari = "com.apple.Safari"

    var run: (String) -> (out: String, err: String)
    var isRunning: (String) -> Bool = { !NSRunningApplication.runningApplications(withBundleIdentifier: $0).isEmpty }
    var fetch: (URL, @escaping (Data?) -> Void) -> Void = YouTubeCover.download
    private let queue = DispatchQueue(label: "youtube")
    private var denied: Set<String> = []        // used only on queue; a browser that refused is not asked again until the app restarts

    init(run: @escaping (String) -> (out: String, err: String)) { self.run = run }
    static func supports(_ app: String) -> Bool { app == safari || chromium.contains(app) }

    /// Calls done on the main queue if a larger cover is found. Otherwise never calls it.
    func find(_ t: Track, done: @escaping (_ cover: String, _ key: String) -> Void) {
        guard Self.supports(t.app), let old = Cover.image(t.cover) else { return }
        queue.async { [self] in
            guard !denied.contains(t.app), isRunning(t.app) else { return }
            let r = run(Self.script(t.app))
            if r.err.contains("-1743") { denied.insert(t.app) }
            guard let id = Self.match(r.out, title: t.title) else { return }
            load(id, ["maxresdefault", "sddefault", "hqdefault"]) { big in
                // Replace the cover only if it shows the same picture, so another video's image never slips in.
                guard let big, Cover.same(old, big), let url = Cover.encode(big) else { return }
                DispatchQueue.main.async { done(url, "yt:" + id) }
            }
        }
    }

    // MARK: Tabs
    static func script(_ app: String) -> String {
        let title = app == safari ? "name" : "title"
        // Do not read incognito windows in Chromium browsers.
        let skip = app == safari || app == "company.thebrowser.Browser" ? "false" : "(mode of w is \"incognito\")"
        return """
        set found to ""
        tell application id "\(app)"
        with timeout of 60 seconds
        repeat with w in windows
        try
        if not \(skip) then
        repeat with t in tabs of w
        try
        set u to URL of t
        if u starts with "https://www.youtube.com/watch?" or u starts with "https://music.youtube.com/watch?" or u starts with "https://youtu.be/" then set found to found & u & tab & (\(title) of t) & linefeed
        end try
        end repeat
        end if
        on error number n
        if n is -1743 then error number -1743
        end try
        end repeat
        end timeout
        end tell
        return found
        """
    }
    /// The video ID of the tab whose title matches. nil if there is none or if different videos match.
    static func match(_ out: String, title: String) -> String? {
        let want = plain(title)
        guard !want.isEmpty else { return nil }
        let ids = Set(out.split(whereSeparator: \.isNewline).compactMap { line -> String? in
            let p = line.split(separator: "\t", maxSplits: 1)
            guard p.count == 2, plain(String(p[1])) == want else { return nil }
            return id(String(p[0]))
        })
        return ids.count == 1 ? ids.first : nil
    }
    static func id(_ s: String) -> String? {
        guard let c = URLComponents(string: s), c.scheme == "https" else { return nil }
        let v: String?
        switch c.host {
        case "www.youtube.com", "music.youtube.com": v = c.path == "/watch" ? c.queryItems?.first { $0.name == "v" }?.value : nil
        case "youtu.be": v = String(c.path.dropFirst())
        default: v = nil
        }
        return v.flatMap { $0.range(of: "^[A-Za-z0-9_-]{11}$", options: .regularExpression) != nil ? $0 : nil }
    }
    /// "(3) Title - YouTube" → "Title"
    static func plain(_ s: String) -> String {
        var t = s.replacingOccurrences(of: "^\\(\\d+\\+?\\) ", with: "", options: .regularExpression)
        t = t.replacingOccurrences(of: " [-|–] YouTube( Music)?$", with: "", options: .regularExpression)
        return String(t.split(whereSeparator: \.isWhitespace).joined(separator: " ").prefix(280))
    }

    // MARK: Images
    private func load(_ id: String, _ names: [String], _ done: @escaping (CGImage?) -> Void) {
        guard let n = names.first, let u = URL(string: "https://i.ytimg.com/vi/\(id)/\(n).jpg") else { return done(nil) }
        fetch(u) { [self] d in
            if let d, let img = Cover.square(d), img.height > 200 { return done(img) }
            load(id, Array(names.dropFirst()), done)
        }
    }
    private static let session = URLSession(configuration: .ephemeral)
    static func download(_ u: URL, _ done: @escaping (Data?) -> Void) {
        session.dataTask(with: URLRequest(url: u, timeoutInterval: 15)) { d, r, _ in
            let ok = (r as? HTTPURLResponse)?.statusCode == 200 && r?.url?.host == "i.ytimg.com" && (d?.count ?? 0) < 5_000_000
            done(ok ? d : nil)
        }.resume()
    }
}
