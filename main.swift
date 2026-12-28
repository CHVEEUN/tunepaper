import AppKit
import EventKit
import ServiceManagement
import WebKit

final class ClickWebView: WKWebView {
    let hover = Hover()
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil, hover.web == nil else { return }
        hover.web = self
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: hover, userInfo: nil))
    }
}
/// Tells the page about the pointer even when the app is not in front (a web view's :hover may only work in an active window).
final class Hover: NSObject {
    weak var web: WKWebView?
    @objc func mouseEntered(with e: NSEvent) { set(true) }
    @objc func mouseExited(with e: NSEvent) { set(false) }
    func set(_ on: Bool) { web?.evaluateJavaScript("document.documentElement.classList.toggle('over',\(on));0", completionHandler: nil) }
}
/// The faint settings button next to the time. It gets clearer under the pointer.
final class GearButton: NSButton {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.filter { $0.owner === self }.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self, userInfo: nil))
    }
    override func hitTest(_ p: NSPoint) -> NSView? { frame.contains(p) ? self : nil }   // clicks between the strokes of the icon count too
    override func mouseEntered(with event: NSEvent) { alphaValue = 1 }
    override func mouseExited(with event: NSEvent) { alphaValue = 0.5 }
}
final class DeskPanel: NSPanel {
    override var canBecomeKey: Bool { true }
}
/// WKUserContentController holds its handler strongly, so pass messages through a weak reference.
final class Relay: NSObject, WKScriptMessageHandler {
    weak var app: AppDelegate?
    init(_ app: AppDelegate) { self.app = app }
    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
        guard let body = m.body as? [String: Any], let cmd = body["cmd"] as? String else { return }
        app?.handle(cmd, body, from: m.webView)
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate, WKNavigationDelegate, NSMenuDelegate {
    let defaults = UserDefaults.standard
    let store = EKEventStore()
    let spotifyID = "com.spotify.client"
    let scriptQueue = DispatchQueue(label: "spotify")
    var statusItem: NSStatusItem!
    var windows: [NSWindow] = []
    var webViews: [WKWebView] = []
    var latest: [String: [String: Any]] = [:]
    var polling = false
    var calWindow: NSWindow?
    var calWeb: WKWebView?
    weak var rangeWeb: WKWebView?
    var range: (start: Date, end: Date)?
    var timers: [Timer] = []

    var background: String { defaults.string(forKey: "background") ?? "cover" }   // cover | sky | own
    var side: String { defaults.string(forKey: "side") ?? "left" }
    let cards = ["events", "todo", "prs"]
    var hiddenCards: Set<String> { Set(defaults.stringArray(forKey: "hiddenCards") ?? []) }
    var hiddenCalendars: Set<String> { Set(defaults.stringArray(forKey: "hiddenCalendars") ?? []) }

    var stageWindow: NSWindow?, controlsWindow: NSWindow?, cardsWindow: NSWindow?, gearWindow: NSWindow?
    var stageWeb: WKWebView?, cardsWeb: WKWebView?
    var sources = Sources(), shown = Sources.Kind.spotify
    var sentTrack: Track?, sentLive = false
    let nowPlaying = NowPlaying.bundled()
    lazy var youtube = YouTubeCover(run: { [weak self] in self?.runScript($0) ?? ("", "") })
    var sharp = (song: "", cover: "", key: "")      // the large YouTube cover for the current song
    let pullRequests = PullRequests()
    var live = false                       // show the music view (playing, or paused for less than 5 minutes)
    var fetching = ""
    var lookKey = ""

    var calendarOn: Bool { !defaults.bool(forKey: "calendarOff") }
    var settings: [String: Any] {
        ["type": "settings", "background": background, "calendarOn": calendarOn, "cardMax": places?.cards.height ?? 760, "cards": cards.filter { !hiddenCards.contains($0) },
         "calMode": defaults.string(forKey: "calMode") ?? "month", "firstWeekday": Calendar.current.firstWeekday]
    }

    /// Default layout. The edge opposite the cards stays free for desktop icons.
    struct Places { var screen, cards, stage, calendar: NSRect }
    var places: Places? {
        guard let s = NSScreen.screens.first else { return nil }
        let v = s.visibleFrame, f = s.frame, margin: CGFloat = 32, width: CGFloat = 300, left = side == "left"
        let cards = NSRect(x: left ? v.minX + margin : v.maxX - margin - width, y: v.minY + 20, width: width, height: v.height - 48)
        let half = max(200, min(430, (left ? f.midX - cards.maxX : cards.minX - f.midX) - 24)).rounded(.down)
        let stage = NSRect(x: f.midX - half, y: v.minY + 14, width: half * 2, height: v.height - 42)
        let calendar = NSRect(x: stage.minX, y: stage.minY + 72, width: stage.width, height: stage.height - 72 - 38)
        return Places(screen: f, cards: cards, stage: stage, calendar: calendar)
    }

    // MARK: Launch
    func applicationDidFinishLaunching(_ n: Notification) {
        buildMenus()
        latest["todos"] = ["type": "todos", "todos": loadTodos()]
        rebuildWindows()
        NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in self?.rebuildWindows() }
        NotificationCenter.default.addObserver(forName: .EKEventStoreChanged, object: store, queue: .main) { [weak self] _ in self?.refreshCalendar() }
        NotificationCenter.default.addObserver(forName: .NSCalendarDayChanged, object: nil, queue: .main) { [weak self] _ in self?.refreshCalendar() }
        NotificationCenter.default.addObserver(forName: NSLocale.currentLocaleDidChangeNotification, object: nil, queue: .main) { [weak self] _ in self.map { $0.push($0.settings) } }
        DistributedNotificationCenter.default().addObserver(forName: Notification.Name("com.spotify.client.PlaybackStateChanged"), object: nil, queue: .main) { [weak self] _ in self?.refreshSpotify() }
        for name in [NSWorkspace.didLaunchApplicationNotification, NSWorkspace.didTerminateApplicationNotification, NSWorkspace.didWakeNotification] {
            NSWorkspace.shared.notificationCenter.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in self?.refreshSpotify() }
        }
        timers.append(Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { [weak self] _ in self?.refreshSpotify() })
        timers.append(Timer.scheduledTimer(withTimeInterval: 300, repeats: true) { [weak self] _ in self?.refreshCalendar() })
        refreshSpotify()
        nowPlaying?.onChange = { [weak self] t in
            guard let self else { return }
            self.sources.set(other: self.sharpen(t)); self.showMusic()
        }
        nowPlaying?.start()
        pullRequests.onChange = { [weak self] m in self?.push(m) }
        timers.append(Timer.scheduledTimer(withTimeInterval: 300, repeats: true) { [weak self] _ in self?.refreshPRs() })
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
            DispatchQueue.main.asyncAfter(deadline: .now() + 8) { self?.refreshPRs() }      // give the network time to reconnect
        }
        refreshPRs()
        store.requestFullAccessToEvents { [weak self] _, _ in DispatchQueue.main.async { self?.refreshCalendar() } }
    }

    // MARK: Windows
    func makeWeb(_ page: String, _ frame: NSRect, plain: Bool = false) -> WKWebView {
        let cfg = WKWebViewConfiguration()
        cfg.userContentController.add(Relay(self), name: "deck")
        cfg.userContentController.addUserScript(WKUserScript(source: Strings.script(), injectionTime: .atDocumentStart, forMainFrameOnly: true))
        if plain { cfg.userContentController.addUserScript(WKUserScript(source: "window.plain=true", injectionTime: .atDocumentStart, forMainFrameOnly: true)) }
        let w = ClickWebView(frame: NSRect(origin: .zero, size: frame.size), configuration: cfg)
        w.navigationDelegate = self
        w.setValue(false, forKey: "drawsBackground")
        w.autoresizingMask = [.width, .height]
        if let url = Bundle.main.url(forResource: page, withExtension: "html") {
            w.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())   // the font sits in the same folder
        }
        webViews.append(w)
        return w
    }

    let deskBehavior: NSWindow.CollectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]

    func rebuildWindows() {
        for w in webViews { w.configuration.userContentController.removeScriptMessageHandler(forName: "deck") }
        windows.forEach { $0.orderOut(nil) }
        calWindow?.orderOut(nil)
        windows = []; webViews = []; calWindow = nil; calWeb = nil
        stageWindow = nil; controlsWindow = nil; cardsWindow = nil; gearWindow = nil; stageWeb = nil; cardsWeb = nil
        applyLook()
        if background != "own" {
            for (i, s) in NSScreen.screens.enumerated() {
                let w = NSWindow(contentRect: s.frame, styleMask: .borderless, backing: .buffered, defer: false)
                w.isReleasedWhenClosed = false
                w.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopWindow)))
                w.collectionBehavior = deskBehavior
                w.ignoresMouseEvents = true
                w.hasShadow = false
                w.backgroundColor = .black
                w.contentView = makeWeb("background", s.frame, plain: i > 0)
                w.setFrame(s.frame, display: true)
                w.orderFront(nil)
                windows.append(w)
            }
        }
        // Just above the desktop icons and below normal windows. The centre view lets clicks through; the parts you press are small windows one level higher.
        guard let p = places else { return }
        let (stage, stageView) = makePanel("stage", p.stage, above: 1)
        stage.ignoresMouseEvents = true
        stageWindow = stage; stageWeb = stageView
        controlsWindow = makePanel("controls", NSRect(x: p.stage.midX - 235, y: p.stage.minY, width: 470, height: 82)).0
        (cardsWindow, cardsWeb) = makePanel("panel", p.cards)
        gearWindow = makeGear(NSRect(x: p.stage.midX + 86, y: p.stage.maxY - 31, width: Self.gearSize, height: Self.gearSize))
        windows += [stageWindow, controlsWindow, cardsWindow, gearWindow].compactMap { $0 }
        if hiddenCards.count == cards.count { cardsWindow?.orderOut(nil) }
        placeCalendar()
    }

    static let gearSize: CGFloat = 36
    func makeGear(_ f: NSRect) -> NSWindow {
        let b = GearButton(frame: NSRect(origin: .zero, size: f.size))
        b.image = NSImage(systemSymbolName: "gearshape.fill", accessibilityDescription: S("settings"))?.withSymbolConfiguration(.init(pointSize: 14, weight: .regular))
        b.isBordered = false; b.imagePosition = .imageOnly; b.contentTintColor = .white
        b.alphaValue = 0.5; b.toolTip = S("settings")
        b.target = self; b.action = #selector(openMenu(_:))
        let p = emptyPanel(f, above: 2)
        p.contentView = b
        p.orderFront(nil)
        return p
    }
    @objc func openMenu(_ b: NSButton) {
        let m = NSMenu()
        menuNeedsUpdate(m)
        m.popUp(positioning: nil, at: NSPoint(x: 0, y: b.isFlipped ? b.bounds.height + 4 : -4), in: b)
    }

    func makePanel(_ page: String, _ f: NSRect, above: Int = 2) -> (NSWindow, WKWebView) {
        let p = emptyPanel(f, above: above), web = makeWeb(page, f)
        p.contentView = web
        p.orderFront(nil)
        return (p, web)
    }
    func emptyPanel(_ f: NSRect, above: Int) -> DeskPanel {
        let p = DeskPanel(contentRect: f, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.isReleasedWhenClosed = false
        p.isFloatingPanel = false
        p.hidesOnDeactivate = false
        p.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopIconWindow)) + above)
        p.collectionBehavior = deskBehavior
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = false
        // Setting this to false explicitly makes the window receive clicks on fully transparent parts too, instead of passing them to the desktop.
        p.ignoresMouseEvents = false
        return p
    }

    /// Places only the calendar again. While it is open, the centre view keeps just the time and a one-line player.
    func placeCalendar() {
        if let w = calWeb {
            w.configuration.userContentController.removeScriptMessageHandler(forName: "deck")
            webViews.removeAll { $0 === w }
        }
        calWindow?.orderOut(nil)
        calWindow = nil; calWeb = nil; range = nil
        push(["type": "picked", "day": 0, "events": []])
        if calendarOn, let p = places { (calWindow, calWeb) = makePanel("calendar", p.calendar) }
        push(settings)
    }
    func showCalendar(_ on: Bool) { defaults.set(!on, forKey: "calendarOff"); placeCalendar() }

    // MARK: Background and text colour
    /// Stores a small copy of the new cover. The last cover is also used when nothing plays and after a restart.
    func fetchCover(_ url: String) {
        guard url.hasPrefix("https://i.scdn.co/"), url != defaults.string(forKey: "coverURL"), url != fetching, let u = URL(string: url) else { return }
        fetching = url
        URLSession.shared.dataTask(with: u) { [weak self] d, _, _ in
            let small = d.flatMap { Look.thumbnail($0) }
            DispatchQueue.main.async {
                guard let self, self.fetching == url else { return }
                self.fetching = ""
                guard let small else { return }
                self.defaults.set(small, forKey: "cover"); self.defaults.set(url, forKey: "coverURL")
                self.applyLook()
            }
        }.resume()
    }
    func applyLook() {
        guard let p = places else { return }
        let key = "\(background) \(side) \(live) \(p.screen) \(p.stage) \(defaults.string(forKey: "coverURL") ?? "")"
        guard key != lookKey else { return }
        lookKey = key
        let w = p.screen.width, x0 = p.screen.minX
        let zones = Look.Zones(cards: (p.cards.minX - x0)...(p.cards.maxX - x0), stage: (p.stage.minX - x0)...(p.stage.maxX - x0), width: w, iconsRight: side == "left")
        var look = Look(), cover = ""
        if background == "own" { look.glass = 0.6 }
        else if background == "cover", let d = defaults.data(forKey: "cover"), let g = Look.grid(d) {
            look = Look.solve(g, p.screen.size, zones, calm: !live)
            cover = "data:image/png;base64," + d.base64EncodedString()
        }
        push(["type": "look", "cover": cover, "calm": !live, "light": look.light,
              "fill": [look.fill.x, look.fill.y, look.fill.z].map { ($0 * 255).rounded() }, "glass": look.glass,
              "stops": Look.stops(zones, center: look.center, right: look.right).map { [$0.x / w, $0.a] }])
    }

    func webView(_ w: WKWebView, decidePolicyFor a: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        decisionHandler(a.request.url?.isFileURL == true ? .allow : .cancel)
    }
    func webViewWebContentProcessDidTerminate(_ w: WKWebView) { w.reload() }

    // MARK: Sending to the pages
    func push(_ m: [String: Any], to only: WKWebView? = nil) {
        if let t = m["type"] as? String { latest[t] = m }
        send(m, to: only.map { [$0] } ?? webViews)
    }
    func send(_ m: [String: Any], to webs: [WKWebView]) {
        guard let d = try? JSONSerialization.data(withJSONObject: m), let s = String(data: d, encoding: .utf8) else { return }
        for w in webs { w.evaluateJavaScript("window.deck&&deck.update(\(s));0", completionHandler: nil) }
    }

    func handle(_ cmd: String, _ body: [String: Any], from web: WKWebView?) {
        switch cmd {
        case "ready":
            latest["settings"] = settings
            if latest["music"] != nil { latest["music"] = musicMessage() }   // use the current playback position
            for m in latest.values { push(m, to: web) }
        case "saveTodos":
            guard let t = body["todos"] as? [[String: Any]] else { return }
            latest["todos"] = ["type": "todos", "todos": t]
            saveTodos(t)
        // Fit the player window to the place the centre view reports.
        case "slot":
            guard web === stageWeb, let s = stageWindow?.frame, let c = controlsWindow else { return }
            let v = ["x", "y", "w", "h"].compactMap { (body[$0] as? NSNumber)?.doubleValue }
            guard v.count == 4, v.allSatisfy({ $0.isFinite }) else { return }
            let r = NSRect(x: s.minX + v[0], y: s.maxY - v[1] - v[3], width: v[2], height: v[3]).intersection(s)
            if r.width > 0, r.height > 0 { c.setFrame(r, display: true) }
        case "gear":
            guard web === stageWeb, let s = stageWindow?.frame, let g = gearWindow,
                  let x = (body["x"] as? NSNumber)?.doubleValue, let y = (body["y"] as? NSNumber)?.doubleValue, x.isFinite, y.isFinite else { return }
            g.setFrameOrigin(NSPoint(x: s.minX + min(max(x - 4, 0), s.width - Self.gearSize), y: s.maxY - min(max(y, 0), s.height) - Self.gearSize / 2))
        // The card window is only as tall as its content, so the rest of the desktop stays clickable.
        case "size":
            guard web === cardsWeb, let p = places?.cards, let c = cardsWindow, let h = (body["h"] as? NSNumber)?.doubleValue, h.isFinite else { return }
            let height = min(max(h, 60), p.height)
            c.setFrame(NSRect(x: p.minX, y: p.maxY - height, width: p.width, height: height), display: true)
        case "pickDay":
            guard web === calWeb, let day = body["day"] as? NSNumber, let events = body["events"] as? [[String: Any]] else { return }
            push(["type": "picked", "day": day, "events": events])
        case "pickToday": if let calWeb { send(["type": "today"], to: [calWeb]) }
        case "playMusic": playMusic()
        case "getSpotify": if let u = URL(string: "https://www.spotify.com/download/mac/") { NSWorkspace.shared.open(u) }
        case "playpause", "next", "prev": control(cmd)
        case "seek":
            if let ms = (body["ms"] as? NSNumber)?.doubleValue, ms.isFinite { control("seek", ms: Int(min(max(ms, 0), 1e9))) }
        case "openSpotify": openApp(spotifyID)
        case "refreshPRs": refreshPRs()
        case "openPR": if let s = body["url"] as? String, let u = PullRequests.link(s) { NSWorkspace.shared.open(u) }
        case "getGH": if let u = URL(string: "https://cli.github.com") { NSWorkspace.shared.open(u) }
        case "openCalendar": openApp("com.apple.iCal")
        case "calMode":
            if let m = body["mode"] as? String, ["month", "week"].contains(m) { defaults.set(m, forKey: "calMode") }
        // Close it on the next turn, so the web view that sent the message does not disappear while handling it.
        case "closeCalendar": DispatchQueue.main.async { self.showCalendar(false) }
        case "toggleCalendarView": DispatchQueue.main.async { self.showCalendar(!self.calendarOn) }
        case "range":
            guard let s = (body["start"] as? NSNumber)?.doubleValue, let e = (body["end"] as? NSNumber)?.doubleValue,
                  s.isFinite, e.isFinite, abs(s) < 8e15, e > s else { return }
            let start = Date(timeIntervalSince1970: s / 1000)
            range = (start, min(Date(timeIntervalSince1970: e / 1000), start.addingTimeInterval(62 * 86400)))
            rangeWeb = web
            sendRange()
        case "openAutomation": openSettings("Privacy_Automation")
        case "openCalendarPrivacy": openSettings("Privacy_Calendars")
        default: break
        }
    }
    func openApp(_ id: String) {
        guard let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) else { return }
        NSWorkspace.shared.openApplication(at: u, configuration: NSWorkspace.OpenConfiguration(), completionHandler: nil)
    }
    func openSettings(_ pane: String) {
        if let u = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)") { NSWorkspace.shared.open(u) }
    }

    func refreshPRs() { if !hiddenCards.contains("prs") { pullRequests.refresh() } }

    // MARK: To-do storage
    var todosURL: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Tunepaper/todos.json")
    }
    func loadTodos() -> [[String: Any]] {
        guard let d = try? Data(contentsOf: todosURL) else { return [] }
        if let t = (try? JSONSerialization.jsonObject(with: d)) as? [[String: Any]] { return t }
        // Keep an unreadable file next to the new one instead of overwriting it.
        try? FileManager.default.moveItem(at: todosURL, to: todosURL.appendingPathExtension("broken-\(Int(Date().timeIntervalSince1970))"))
        return []
    }
    func saveTodos(_ t: [[String: Any]]) {
        do {
            try FileManager.default.createDirectory(at: todosURL.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONSerialization.data(withJSONObject: t, options: .prettyPrinted).write(to: todosURL, options: .atomic)
        } catch { NSLog("Could not save to-dos: \(error)") }
    }

    // MARK: Spotify (reads and controls the app on this Mac with AppleScript; no sign-in or API key)
    func runScript(_ src: String) -> (out: String, err: String) {
        let p = Process(), o = Pipe(), e = Pipe()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        p.arguments = ["-e", src]
        p.standardOutput = o; p.standardError = e
        do { try p.run() } catch { return ("", "\(error)") }
        let out = o.fileHandleForReading.readDataToEndOfFile(), err = e.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return (String(decoding: out, as: UTF8.self), String(decoding: err, as: UTF8.self))
    }
    var spotifyRunning: Bool { !NSRunningApplication.runningApplications(withBundleIdentifier: spotifyID).isEmpty }

    func spotify(_ command: String) {
        guard spotifyRunning else { return }
        scriptQueue.async { [weak self] in
            guard let self else { return }
            _ = self.runScript("tell application id \"\(self.spotifyID)\" to \(command)")
            DispatchQueue.main.async { self.refreshSpotify() }
        }
    }
    /// Resumes the app used last if it is still there, otherwise Spotify (opening it first if needed).
    func playMusic() {
        if shown == .other, sources.other != nil { return control("playpause") }
        if spotifyRunning { return spotify("play") }
        guard let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: spotifyID) else { return }
        let c = NSWorkspace.OpenConfiguration(); c.activates = false
        NSWorkspace.shared.openApplication(at: u, configuration: c) { [weak self] _, _ in
            DispatchQueue.main.asyncAfter(deadline: .now() + 4) { self?.spotify("play") }
        }
    }
    /// Sends commands only to the app shown on screen.
    func control(_ cmd: String, ms: Int = 0) {
        if shown == .spotify {
            switch cmd {
            case "playpause": spotify("playpause")
            case "next": spotify("next track")
            case "prev": spotify("previous track")
            default: spotify("set player position to \(max(0, ms) / 1000)")
            }
            return
        }
        guard let t = sources.other, let np = nowPlaying else { return }
        switch cmd {
        case "playpause":
            let own = t.playing ? 1 : 0
            if t.can(own) { np.send(own) } else if t.can(2) { np.send(2) }
        case "next": if t.can(4) { np.send(4) }
        case "prev": if t.can(5) { np.send(5) }
        default: if t.can(24), t.durationMs > 0 { np.seek(ms: min(max(0, ms), Int(t.durationMs))) }
        }
    }
    func pushMusic(_ music: [String: Any]) { sources.set(spotify: music); showMusic() }
    func showMusic() {
        shown = sources.pick()
        live = sources.live(shown)
        // Other apps' information includes the cover and is large, so send it only when it changed.
        if shown == .other, let t = sources.other {
            if t != sentTrack || live != sentLive { push(musicMessage()) }
            sentTrack = t; sentLive = live
            if live, !t.coverKey.isEmpty { keepCover(t) }
        } else {
            sentTrack = nil
            let m = musicMessage()
            push(m)
            if live, let art = m["artwork"] as? String { fetchCover(art) }
        }
        applyLook()
    }
    func musicMessage() -> [String: Any] {
        var m = shown == .other ? sources.other?.message ?? sources.spotify : sources.spotify
        m["view"] = live ? "now" : "idle"
        return m
    }
    /// Replaces a small YouTube cover with a large one. Looks it up once per song and shows the small one until then.
    func sharpen(_ track: Track?) -> Track? {
        guard var t = track, YouTubeCover.supports(t.app), !t.coverKey.isEmpty else { return track }
        let song = [t.app, t.title, t.artist, t.coverKey].joined(separator: "\n")
        if song != sharp.song {
            sharp = (song, "", "")
            guard let size = Cover.image(t.cover), min(size.width, size.height) < YouTubeCover.small else { return t }
            // Give the tab title a moment to change to the new song.
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak self] in
                guard let self, self.sharp.song == song else { return }
                self.youtube.find(t) { cover, key in
                    guard self.sharp.song == song else { return }
                    self.sharp.cover = cover; self.sharp.key = key
                    if let now = self.sources.other, now.title == t.title, now.coverKey == t.coverKey { self.sources.set(other: self.sharpen(now)); self.showMusic() }
                }
            }
        }
        if !sharp.cover.isEmpty { t.cover = sharp.cover; t.coverKey = sharp.key }
        return t
    }
    /// Keeps other apps' covers as the last cover too, for the background and text colours.
    func keepCover(_ t: Track) {
        guard t.coverKey != defaults.string(forKey: "coverURL"), let i = t.cover.firstIndex(of: ","),
              let d = Data(base64Encoded: String(t.cover[t.cover.index(after: i)...])), let small = Look.thumbnail(d) else { return }
        fetching = ""
        defaults.set(small, forKey: "cover"); defaults.set(t.coverKey, forKey: "coverURL")
    }
    func refreshSpotify() {
        guard NSWorkspace.shared.urlForApplication(withBundleIdentifier: spotifyID) != nil else { return pushMusic(["type": "music", "state": "missing"]) }
        guard spotifyRunning else { return pushMusic(["type": "music", "state": "closed"]) }
        guard !polling else { return }
        polling = true
        let src = """
        tell application id "\(spotifyID)"
          set s to player state as string
          if s is "stopped" then return s
          set z to character id 31
          set t to current track
          set c to ""
          try
            set c to artwork url of t
          end try
          return s & z & (name of t) & z & (artist of t) & z & (album of t) & z & c & z & (duration of t) & z & (((player position) * 1000) as integer)
        end tell
        """
        scriptQueue.async { [weak self] in
            guard let self else { return }
            let r = self.runScript(src)
            var m: [String: Any] = ["type": "music", "state": "stopped"]
            let f = r.out.trimmingCharacters(in: .newlines).components(separatedBy: "\u{1F}")
            if r.err.contains("-1743") { m["state"] = "denied" }
            else if f.count == 7 {
                m = ["type": "music", "state": f[0], "name": f[1], "artist": f[2], "album": f[3],
                     "artwork": f[4], "duration": Int(f[5]) ?? 0, "position": Int(f[6]) ?? 0]
            }
            DispatchQueue.main.async { self.polling = false; self.pushMusic(m) }
        }
    }

    // MARK: Calendar (every account on this Mac: iCloud, Google, Outlook and so on)
    func refreshCalendar() {
        let c = Calendar.current, start = c.startOfDay(for: Date()), end = c.date(byAdding: .day, value: 7, to: start)!
        push(calendarMessage("calendar", start, end))
        sendRange()
    }
    /// Sends the range the calendar view asked for last, only to that web view.
    func sendRange() {
        guard let r = range, let web = rangeWeb else { return }
        var m = calendarMessage("range", r.start, r.end)
        m["start"] = (r.start.timeIntervalSince1970 * 1000).rounded()
        m["end"] = (r.end.timeIntervalSince1970 * 1000).rounded()
        send(m, to: [web])
    }
    func calendarMessage(_ type: String, _ start: Date, _ end: Date) -> [String: Any] {
        let status = EKEventStore.authorizationStatus(for: .event)
        guard status == .fullAccess else { return ["type": type, "state": status == .notDetermined ? "ask" : "denied", "events": []] }
        let hidden = hiddenCalendars
        let cals = store.calendars(for: .event).filter { !hidden.contains($0.calendarIdentifier) }
        var events: [[String: Any]] = []
        if !cals.isEmpty {   // an empty array would search every calendar, so skip it
            for e in store.events(matching: store.predicateForEvents(withStart: start, end: end, calendars: cals)) {
                events.append(["title": e.title ?? S("untitled"), "start": e.startDate.timeIntervalSince1970 * 1000, "end": e.endDate.timeIntervalSince1970 * 1000,
                               "allDay": e.isAllDay, "location": (e.location ?? "").components(separatedBy: .newlines)[0], "color": hex(e.calendar.color)])
            }
        }
        return ["type": type, "state": "ok", "events": events]
    }
    func hex(_ c: NSColor?) -> String {
        guard let r = c?.usingColorSpace(.sRGB) else { return "#9aa7b4" }
        let v = [r.redComponent, r.greenComponent, r.blueComponent].map { Int((min(max($0, 0), 1) * 255).rounded()) }
        return String(format: "#%02x%02x%02x", v[0], v[1], v[2])
    }

    // MARK: Menu bar
    func buildMenus() {
        // An Edit menu makes ⌘C, ⌘V and so on work in the text field.
        let main = NSMenu(), item = NSMenuItem(), edit = NSMenu(title: S("edit"))
        edit.addItem(withTitle: S("undo"), action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: S("cut"), action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: S("copy"), action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: S("paste"), action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: S("selectAll"), action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        item.submenu = edit; main.addItem(NSMenuItem()); main.addItem(item); NSApp.mainMenu = main

        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem.button?.image = NSImage(systemSymbolName: "sun.horizon", accessibilityDescription: S("app"))
        let m = NSMenu(); m.delegate = self; statusItem.menu = m
    }
    func menuNeedsUpdate(_ m: NSMenu) {
        m.removeAllItems()
        func add(_ to: NSMenu, _ title: String, _ sel: Selector, _ value: String? = nil, on: Bool = false) {
            let i = NSMenuItem(title: title, action: sel, keyEquivalent: "")
            i.target = self; i.representedObject = value; i.state = on ? .on : .off; to.addItem(i)
        }
        func sub(_ title: String) -> NSMenu {
            let i = NSMenuItem(title: title, action: nil, keyEquivalent: ""), s = NSMenu(); i.submenu = s; m.addItem(i); return s
        }
        let b = sub(S("background"))
        add(b, S("bgCover"), #selector(setBackground(_:)), "cover", on: background == "cover")
        add(b, S("bgSky"), #selector(setBackground(_:)), "sky", on: background == "sky")
        add(b, S("bgOwn"), #selector(setBackground(_:)), "own", on: background == "own")
        let s = sub(S("position"))
        add(s, S("left"), #selector(setSide(_:)), "left", on: side == "left")
        add(s, S("right"), #selector(setSide(_:)), "right", on: side == "right")
        add(m, S("bigCalendar"), #selector(toggleCalendarView), on: calendarOn)
        let k = sub(S("cards"))
        for c in cards { add(k, S(c), #selector(toggleCard(_:)), c, on: !hiddenCards.contains(c)) }
        if EKEventStore.authorizationStatus(for: .event) == .fullAccess {
            let c = sub(S("calendars"))
            for k in store.calendars(for: .event).sorted(by: { $0.title < $1.title }) {
                add(c, k.title, #selector(toggleCalendar(_:)), k.calendarIdentifier, on: !hiddenCalendars.contains(k.calendarIdentifier))
            }
        }
        m.addItem(.separator())
        add(m, S("login"), #selector(toggleLogin), on: SMAppService.mainApp.status == .enabled)
        add(m, S("quit"), #selector(quit))
    }
    @objc func setBackground(_ i: NSMenuItem) { defaults.set(i.representedObject as? String, forKey: "background"); rebuildWindows() }
    @objc func setSide(_ i: NSMenuItem) { defaults.set(i.representedObject as? String, forKey: "side"); rebuildWindows() }
    @objc func toggleCalendarView() { showCalendar(!calendarOn) }
    @objc func toggleCard(_ i: NSMenuItem) {
        guard let id = i.representedObject as? String else { return }
        var h = hiddenCards
        if h.remove(id) == nil { h.insert(id) }
        defaults.set(Array(h), forKey: "hiddenCards")
        push(settings); refreshPRs()
        if h.count == cards.count { cardsWindow?.orderOut(nil) } else { cardsWindow?.orderFront(nil) }
    }
    @objc func toggleCalendar(_ i: NSMenuItem) {
        guard let id = i.representedObject as? String else { return }
        var h = hiddenCalendars
        if h.remove(id) == nil { h.insert(id) }
        defaults.set(Array(h), forKey: "hiddenCalendars"); refreshCalendar()
    }
    @objc func toggleLogin() {
        do { if SMAppService.mainApp.status == .enabled { try SMAppService.mainApp.unregister() } else { try SMAppService.mainApp.register() } }
        catch { NSLog("Could not change open at login: \(error)"); SMAppService.openSystemSettingsLoginItems() }
    }
    func applicationWillTerminate(_ n: Notification) { nowPlaying?.stop() }
    @objc func quit() { NSApp.terminate(nil) }
}

Migration.run()
let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
