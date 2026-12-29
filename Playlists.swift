import AppKit

/// A saved playlist, album or artist. Only its ID is kept from the link, and every address is built again from it.
struct Playlist: Equatable {
    enum Service: String { case spotify, youtube, music }      // music is YouTube Music
    enum Kind: String { case playlist, album, artist }      // on YouTube an artist is a channel, by ID or @handle
    var service: Service, kind = Kind.playlist, code: String, name = ""

    var id: String { "\(service.rawValue):\(kind.rawValue):\(code)" }
    var uri: String { "spotify:\(kind.rawValue):\(code)" }
    /// YouTube has no address that starts an artist's songs, so this only opens the page.
    var page: Bool { service != .spotify && kind == .artist }
    /// Opens it: in the Spotify app, or in the browser at the first song.
    var url: URL {
        let path = !page ? "watch?list=\(code)" : code.hasPrefix("@") ? code : "channel/\(code)"
        return URL(string: service == .spotify ? uri : "https://\(service == .music ? "music" : "www").youtube.com/\(path)")!
    }
    /// The services' public name lookup. It needs no sign-in. YouTube has none for channels.
    var lookup: URL? {
        page ? nil : URL(string: service == .spotify ? "https://open.spotify.com/oembed?url=https://open.spotify.com/\(kind.rawValue)/\(code)"
                                        : "https://www.youtube.com/oembed?format=json&url=https://www.youtube.com/playlist?list%3D\(code)")
    }
    var json: [String: Any] { ["id": id, "service": service.rawValue, "name": name, "page": page] }

    init(service: Service, kind: Kind = .playlist, code: String, name: String = "") { self.service = service; self.kind = kind; self.code = code; self.name = name }
    init?(json: [String: Any]) {
        guard let id = json["id"] as? String, let name = json["name"] as? String else { return nil }
        let p = id.components(separatedBy: ":")
        guard p.count == 3, let s = Service(rawValue: p[0]), let k = Kind(rawValue: p[1]), Self.valid(p[2], s, k) else { return nil }
        self.init(service: s, kind: k, code: p[2], name: Self.clean(name))
    }
    init?(link: String) {
        let text = link.trimmingCharacters(in: .whitespacesAndNewlines)
        var kind = "", code = "", service = Service.spotify
        if text.hasPrefix("spotify:") {
            let p = text.components(separatedBy: ":")
            guard p.count == 3 else { return nil }
            (kind, code) = (p[1], p[2])
        } else {
            guard let c = URLComponents(string: text.contains("://") ? text : "https://" + text), ["https", "http"].contains(c.scheme?.lowercased() ?? "") else { return nil }
            switch c.host?.lowercased() ?? "" {
            case "open.spotify.com":
                var p = c.path.split(separator: "/").map(String.init)
                if p.first?.hasPrefix("intl-") == true { p.removeFirst() }
                guard p.count == 2 else { return nil }
                (kind, code) = (p[0], p[1])
            case "music.youtube.com": service = .music
            case "youtube.com", "www.youtube.com", "m.youtube.com": service = .youtube
            default: return nil
            }
            if service != .spotify {
                let p = c.path.split(separator: "/").map(String.init)
                if p.first == "channel", p.count > 1 { (kind, code) = ("artist", p[1]) }
                else if let h = p.first, h.hasPrefix("@") { (kind, code) = ("artist", h) }
                else { kind = "playlist"; code = c.queryItems?.first { $0.name == "list" }?.value ?? "" }
            }
        }
        guard let k = Kind(rawValue: kind), Self.valid(code, service, k) else { return nil }
        self.init(service: service, kind: k, code: code)
    }
    private static func valid(_ s: String, _ service: Service, _ kind: Kind) -> Bool {
        func plain(_ s: Substring, _ also: String = "") -> Bool { s.utf8.allSatisfy { (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) || also.utf8.contains($0) } }
        if service == .spotify { return s.utf8.count == 22 && plain(s[...]) }
        switch kind {
        case .playlist: return (2...100).contains(s.utf8.count) && plain(s[...], "-_")
        case .album: return false
        case .artist: return s.hasPrefix("@") ? (4...31).contains(s.utf8.count) && plain(s.dropFirst(), "-_.") : s.hasPrefix("UC") && s.utf8.count == 24 && plain(s[...], "-_")
        }
    }
    static func clean(_ s: String) -> String { String(s.components(separatedBy: .controlCharacters).joined(separator: " ").trimmingCharacters(in: .whitespaces).prefix(100)) }
}

/// The saved list, kept in its own file next to the to-dos.
final class Playlists {
    let file: URL
    private(set) var items: [Playlist] = []
    var fetch: (URL, @escaping (Data?) -> Void) -> Void = { url, done in
        let c = URLSessionConfiguration.ephemeral; c.timeoutIntervalForRequest = 6; c.httpShouldSetCookies = false
        let s = URLSession(configuration: c)
        s.dataTask(with: url) { d, r, _ in DispatchQueue.main.async { done((r as? HTTPURLResponse)?.statusCode == 200 ? d : nil) } }.resume()
        s.finishTasksAndInvalidate()
    }

    init(_ file: URL) {
        self.file = file
        guard let d = try? Data(contentsOf: file) else { return }
        if let a = (try? JSONSerialization.jsonObject(with: d)) as? [[String: Any]] { items = a.compactMap(Playlist.init(json:)) }
        else { try? FileManager.default.moveItem(at: file, to: file.appendingPathExtension("broken-\(Int(Date().timeIntervalSince1970))")) }
    }
    private func save() {
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONSerialization.data(withJSONObject: items.map(\.json), options: .prettyPrinted).write(to: file, options: .atomic)
        } catch { NSLog("Could not save playlists: \(error)") }
    }
    /// Asks for the name once, when the link is added. It is saved either way.
    func add(_ link: String, done: @escaping (_ added: String?, _ error: String?) -> Void) {
        guard let p = Playlist(link: link) else { return done(nil, "listBadLink") }
        if items.contains(where: { $0.id == p.id }) { return done(nil, "listTwice") }
        let ask = p.lookup.map { url in { self.fetch(url, $0) } } ?? { $0(nil) }
        ask { [weak self] d in
            guard let self, !self.items.contains(where: { $0.id == p.id }) else { return done(nil, nil) }
            let title = d.flatMap { (try? JSONSerialization.jsonObject(with: $0)) as? [String: Any] }?["title"] as? String
            var q = p; q.name = Playlist.clean(title ?? "")
            if q.name.isEmpty, p.code.hasPrefix("@") { q.name = String(p.code.dropFirst()) }
            if q.name.isEmpty { q.name = S(["playlist": "listOne", "album": "listAlbum", "artist": "listArtist"][p.kind.rawValue]!) }
            self.items.append(q); self.save(); done(q.id, nil)
        }
    }
    func rename(_ id: String, _ name: String) {
        let n = Playlist.clean(name)
        guard let i = items.firstIndex(where: { $0.id == id }), !n.isEmpty else { return }
        items[i].name = n; save()
    }
    func remove(_ id: String) { items.removeAll { $0.id == id }; save() }
    func move(_ id: String, by: Int) {
        guard let i = items.firstIndex(where: { $0.id == id }), items.indices.contains(i + by) else { return }
        items.swapAt(i, i + by); save()
    }
}

/// Starting a playlist makes Spotify open its window again. If no window was on screen before, this hides Spotify as soon as one appears.
/// Hiding it beforehand does not help: a minimised window still comes back.
final class WindowKeeper {
    private let pid: pid_t, app: NSRunningApplication, end = Date().addingTimeInterval(4)
    private var timer: Timer?
    /// Returns nil when a window is on screen, so an open window is never touched.
    /// Being the active app doesn't count: Spotify can stay active after its window is minimised.
    init?(_ app: NSRunningApplication) {
        self.app = app; pid = app.processIdentifier
        if Self.visible(pid) { return nil }
        timer = Timer.scheduledTimer(withTimeInterval: 0.03, repeats: true) { [weak self] t in
            guard let self, Date() < self.end else { return t.invalidate() }
            guard Self.visible(self.pid) else { return }
            if self.app.isHidden { return t.invalidate() }      // going away
            self.app.hide()
        }
    }
    func stop() { timer?.invalidate() }
    deinit { stop() }
    static func visible(_ pid: pid_t) -> Bool {
        let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
        return all.contains { $0[kCGWindowOwnerPID as String] as? pid_t == pid && $0[kCGWindowLayer as String] as? Int == 0 }
    }
}

/// Starts a playlist in Spotify. This is the only place that knows how, so it is easy to change if Spotify's command does.
final class PlaylistPlayer {
    enum Result { case playing, opened, denied, missing }
    var installed: () -> Bool, running: () -> Bool
    var launch: (@escaping () -> Void) -> Void      // opens Spotify in the background and calls back when it should be ready
    var script: (String) -> (out: String, err: String)      // called off the main thread
    var open: (URL) -> Void
    var keep: () -> WindowKeeper? = { nil }      // called on the main thread just before the command
    var patience = 3.0
    private var keeper: WindowKeeper?
    private var turn = 0
    init(installed: @escaping () -> Bool, running: @escaping () -> Bool, launch: @escaping (@escaping () -> Void) -> Void, script: @escaping (String) -> (out: String, err: String), open: @escaping (URL) -> Void) {
        self.installed = installed; self.running = running; self.launch = launch; self.script = script; self.open = open
    }
    func play(_ p: Playlist, done: @escaping (Result) -> Void) {
        guard p.service == .spotify else { open(p.url); return done(.opened) }
        guard installed() else { return done(.missing) }
        turn += 1
        let now = turn
        if running() { start(p, now, done) } else { launch { [weak self] in if self?.turn == now { self?.start(p, now, done) } } }
    }
    /// If the song has not changed after three seconds, shows the playlist in Spotify instead, so you can press play there.
    private func start(_ p: Playlist, _ now: Int, _ done: @escaping (Result) -> Void) {
        let state = "if player state is playing then return (id of current track) & \" \" & (player position as integer)"
        keeper?.stop(); keeper = keep()
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self else { return }
            func finish(_ r: Result) { DispatchQueue.main.async { if self.turn == now { if r == .opened { self.keeper?.stop(); self.open(p.url) }; done(r) } } }
            /// The song and the second it is at.
            func song() -> [Substring] { (self.running() ? self.script("tell application id \"com.spotify.client\"\n\(state)\nend tell").out.trimmingCharacters(in: .whitespacesAndNewlines) : "").split(separator: " ") }
            let before = song(), r = self.running() ? self.script("tell application id \"com.spotify.client\" to play track \"\(p.uri)\"") : (out: "", err: "closed")
            if r.err.contains("-1743") { return finish(.denied) }
            if !r.err.isEmpty { return finish(.opened) }
            let end = Date().addingTimeInterval(self.patience)
            while Date() < end {
                Thread.sleep(forTimeInterval: 0.3)
                let s = song()
                guard s.count == 2 else { continue }
                // The same song counts too when it starts again from the beginning.
                if s[0] != before.first || (Int(s[1]) ?? 0) < (before.last.flatMap { Int($0) } ?? 0) { return finish(.playing) }
            }
            finish(.opened)
        }
    }
}
