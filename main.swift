import AppKit
import EventKit
import ServiceManagement
import WebKit

final class ClickWebView: WKWebView {
    let hover = Hover()
    var follows = true      // whether the page reacts to the pointer
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard follows, window != nil, hover.web == nil else { return }
        hover.web = self
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: hover, userInfo: nil))
    }
}
/// Tells the page where the pointer is. WebKit's own :hover only works in the window that has the keyboard, and these windows rarely do.
final class Hover: NSObject {
    weak var web: WKWebView?
    private var next: NSPoint?, busy = false
    @objc(mouseEntered:) func mouseEntered(with e: NSEvent) { move(e) }
    @objc(mouseMoved:) func mouseMoved(with e: NSEvent) { move(e) }
    @objc(mouseExited:) func mouseExited(with e: NSEvent) { send(NSPoint(x: -1, y: -1)) }
    private func move(_ e: NSEvent) { if let web { send(web.convert(e.locationInWindow, from: nil)) } }
    /// One message at a time; only the latest position waits.
    func send(_ p: NSPoint) {
        guard !busy, let web else { next = p; return }
        busy = true; next = nil
        web.callAsyncJavaScript("window.pointer?.(x,y)", arguments: ["x": p.x, "y": p.y], in: nil, in: .page) { [weak self] _ in
            guard let self else { return }
            self.busy = false
            if let n = self.next { self.send(n) }
        }
    }
    /// Marks what is under the pointer with data-hot, and makes the page's :hover rules use that mark instead.
    static let script = """
    (()=>{let hot=[],x=-1,y=-1;const root=document.documentElement;
     const mark=()=>{const now=[];for(let e=x<0?null:document.elementFromPoint(x,y);e&&e!==root;e=e.parentElement)now.push(e);
      for(const e of hot)if(!now.includes(e))e.removeAttribute('data-hot');for(const e of now)if(!e.hasAttribute('data-hot'))e.setAttribute('data-hot','');hot=now};
     window.pointer=(a,b)=>{x=a;y=b;root.classList.toggle('over',a>=0);mark()};
     addEventListener('DOMContentLoaded',()=>{for(const s of document.styleSheets)for(const r of s.cssRules)if(r.selectorText?.includes(':hover'))r.selectorText=r.selectorText.replaceAll(':hover','[data-hot]');
      new MutationObserver(()=>{if(x>=0)mark()}).observe(document.body,{childList:true,subtree:true})})})();
    """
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
    var backgrounds: [CGDirectDisplayID: (window: NSWindow, web: WKWebView)] = [:]
    var applied: [Display] = []            // the displays the windows are laid out for
    var displayTimer: Timer?
    var baseColor = NSColor(srgbRed: 0.09, green: 0.13, blue: 0.17, alpha: 1)      // behind a page that has not been drawn yet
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

    var stageWindow: NSWindow?, controlsWindow: NSWindow?, cardsWindow: NSWindow?, gearWindow: NSWindow?, recordWindow: NSWindow?
    var stageWeb: WKWebView?, cardsWeb: WKWebView?
    var sources = Sources(), shown = Sources.Kind.spotify
    var sentTrack: Track?, sentLive = false
    let nowPlaying = NowPlaying.bundled()
    lazy var youtube = YouTubeCover(run: { [weak self] in self?.runScript($0) ?? ("", "") })
    var sharp = (song: "", cover: "", key: "")      // the large YouTube cover for the current song
    let pullRequests = PullRequests()
    let lyrics = Lyrics()
    var lyricsOn: Bool { defaults.bool(forKey: "lyricsOn") }
    lazy var playlists = Playlists(todosURL.deletingLastPathComponent().appendingPathComponent("playlists.json"))
    lazy var playlistPlayer = PlaylistPlayer(
        installed: { [spotifyID] in NSWorkspace.shared.urlForApplication(withBundleIdentifier: spotifyID) != nil },
        running: { [spotifyID] in !NSRunningApplication.runningApplications(withBundleIdentifier: spotifyID).isEmpty },
        launch: { [weak self] ready in self?.launchSpotify(ready) },
        script: { [weak self] in self?.runScript($0) ?? ("", "closed") },
        open: { NSWorkspace.shared.open($0) })
    var spotifyApp: NSRunningApplication? { NSRunningApplication.runningApplications(withBundleIdentifier: spotifyID).first }
    var listsWindow: NSWindow?, listsWeb: WKWebView?, listsWatch: [Any] = []
    lazy var volume = VolumeControl([.spotify: VolumePort(read: { [weak self] in self?.spotifyVolume() }, write: { [weak self] in self?.setSpotifyVolume($0) }), .mac: MacVolume().port])
    var volumeTarget: VolumeControl.Target { shown == .spotify ? .spotify : .mac }
    var live = false                       // show the music view (playing, or paused for less than 5 minutes)
    var fetching = ""
    var lookKey = "", lookID = 0, waiting: Set<ObjectIdentifier> = [], nextShow: [String: Any]?, shownAt = Date.distantPast

    /// Follows the window itself, not the saved setting, so the centre view never makes room for a calendar that is not there.
    var calendarOn: Bool { calWindow != nil }
    var settings: [String: Any] {
        ["type": "settings", "background": background, "calendarOn": calendarOn, "cardMax": places?.cards.height ?? 760, "cards": cards.filter { !hiddenCards.contains($0) },
         "calMode": defaults.string(forKey: "calMode") ?? "month", "firstWeekday": Calendar.current.firstWeekday,
         "knob": true, "lists": true, "lyrics": lyricsOn]      // the shared pages show these parts only when the app has them; the Windows version does not
    }

    struct Display: Equatable { var id: CGDirectDisplayID, frame, visible: NSRect, scale: CGFloat, uuid = "", name = "" }
    var displays: () -> [Display] = {
        NSScreen.screens.map { s in
            let id = (s.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value ?? 0
            // The ID can change when a display is connected again, so the choice is stored as a UUID.
            let uuid = CGDisplayCreateUUIDFromDisplayID(id).map { CFUUIDCreateString(nil, $0.takeRetainedValue()) as String } ?? ""
            return Display(id: id, frame: s.frame, visible: s.visibleFrame, scale: s.backingScaleFactor, uuid: uuid, name: s.localizedName)
        }
    }
    /// The display with the time, music and cards: the chosen one while it is connected, otherwise the main one.
    var home: Display? {
        let chosen = defaults.string(forKey: "display") ?? ""
        return applied.first { !chosen.isEmpty && $0.uuid == chosen } ?? applied.first
    }

    /// Default layout. The edge opposite the cards stays free for desktop icons.
    struct Places { var screen, cards, stage, calendar: NSRect }
    var places: Places? {
        guard let s = home else { return nil }
        let v = s.visible, f = s.frame, margin: CGFloat = 32, width: CGFloat = 300, left = side == "left"
        let cards = NSRect(x: left ? v.minX + margin : v.maxX - margin - width, y: v.minY + 20, width: width, height: v.height - 48)
        var half = min(430, (left ? f.midX - cards.maxX : cards.minX - f.midX) - 24), mid = f.midX
        // On a narrow or upright display there is little room around the middle, so centre the view in the space next to the cards.
        if half < 300 {
            half = max(200, min(300, (left ? v.maxX - margin - cards.maxX - 24 : cards.minX - 24 - v.minX - margin) / 2))
            mid = left ? max(f.midX, cards.maxX + 24 + half) : min(f.midX, cards.minX - 24 - half)
        }
        half = half.rounded(.down)
        let stage = NSRect(x: mid - half, y: v.minY + 14, width: half * 2, height: v.height - 42)
        let calendar = NSRect(x: stage.minX, y: stage.minY + 72, width: stage.width, height: stage.height - 72 - 38)
        return Places(screen: f, cards: cards, stage: stage, calendar: calendar)
    }

    // MARK: Launch
    func applicationDidFinishLaunching(_ n: Notification) {
        buildMenus()
        latest["todos"] = ["type": "todos", "todos": loadTodos()]
        layoutWindows()
        NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in self?.displaysChanged() }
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
        lyrics.onChange = { [weak self] l in self?.push(["type": "lyrics", "lines": l.map { [$0.ms, $0.text] as [Any] }], to: self?.stageWeb) }
        timers.append(Timer.scheduledTimer(withTimeInterval: 300, repeats: true) { [weak self] _ in self?.refreshPRs() })
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
            DispatchQueue.main.asyncAfter(deadline: .now() + 8) { self?.refreshPRs() }      // give the network time to reconnect
        }
        refreshPRs()
        store.requestFullAccessToEvents { [weak self] _, _ in DispatchQueue.main.async { self?.refreshCalendar() } }
    }

    // MARK: Windows
    func makeWeb(_ page: String, _ frame: NSRect) -> WKWebView {
        let cfg = WKWebViewConfiguration()
        cfg.userContentController.add(Relay(self), name: "deck")
        cfg.userContentController.addUserScript(WKUserScript(source: Strings.script() + Look.script + Hover.script, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        let w = ClickWebView(frame: NSRect(origin: .zero, size: frame.size), configuration: cfg)
        w.follows = !["stage", "background"].contains(page)      // these only show things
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

    /// Makes the windows match the displays and settings. Existing windows are moved, never replaced, so the desktop does not flash.
    func layoutWindows() {
        let now = displays()
        guard !now.isEmpty else { return }      // no display for a moment, such as while closing the lid
        applied = now
        closeLists()
        applyLook()
        layoutBackgrounds(now)
        guard let p = places else { return }
        if stageWindow == nil { makeCards(p) } else { moveCards(p) }
        push(settings)
    }
    /// macOS also reports display changes when nothing we use has changed, and often several in a row.
    func displaysChanged() {
        displayTimer?.invalidate()
        // Cover a new or returning display at once, and wait for the others to settle.
        if background != "own", displays().contains(where: { backgrounds[$0.id]?.window.isVisible != true }) { return layoutWindows() }
        displayTimer = Timer.scheduledTimer(withTimeInterval: 0.4, repeats: false) { [weak self] _ in
            guard let self, self.displays() != self.applied else { return }
            self.layoutWindows()
        }
    }
    func layoutBackgrounds(_ now: [Display]) {
        // Hide the window of a display that went away and keep it, already drawn, for when the display returns. Keep only the latest one.
        for (id, b) in backgrounds where background == "own" || !now.contains(where: { $0.id == id }) {
            if background == "own" || !b.window.isVisible { drop(b.web); backgrounds[id] = nil }
            b.window.orderOut(nil)
        }
        guard background != "own" else { return }
        for d in now {
            if let b = backgrounds[d.id] {
                if b.window.frame != d.frame { b.window.setFrame(d.frame, display: true) }
                if !b.window.isVisible { b.window.orderFront(nil) }
                continue
            }
            let w = NSWindow(contentRect: d.frame, styleMask: .borderless, backing: .buffered, defer: false)
            w.isReleasedWhenClosed = false
            w.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopWindow)))
            w.collectionBehavior = deskBehavior
            w.ignoresMouseEvents = true
            w.hasShadow = false
            w.backgroundColor = baseColor
            w.alphaValue = 0      // shown once its page is drawn
            let web = makeWeb("background", d.frame)
            w.contentView = web
            w.setFrame(d.frame, display: true)
            w.orderFront(nil)
            backgrounds[d.id] = (w, web)
            DispatchQueue.main.asyncAfter(deadline: .now() + 3) { [weak w] in w?.alphaValue = 1 }      // in case the page never reports
        }
    }
    func drop(_ web: WKWebView) {
        web.configuration.userContentController.removeScriptMessageHandler(forName: "deck")
        webViews.removeAll { $0 === web }
    }
    // Just above the desktop icons and below normal windows. The centre view lets clicks through; the parts you press are small windows one level higher.
    func makeCards(_ p: Places) {
        let (stage, stageView) = makePanel("stage", p.stage, above: 1)
        stage.ignoresMouseEvents = true
        stageWindow = stage; stageWeb = stageView
        controlsWindow = makePanel("controls", NSRect(x: p.stage.midX - 235, y: p.stage.minY, width: 470, height: 82)).0
        (cardsWindow, cardsWeb) = makePanel("panel", p.cards)
        gearWindow = makeGear(NSRect(x: p.stage.midX + 86, y: p.stage.maxY - 31, width: Self.gearSize, height: Self.gearSize))
        recordWindow = makeRecord()
        tintGear(animated: false)
        if hiddenCards.count == cards.count { cardsWindow?.orderOut(nil) }
        placeCalendar()
    }
    func moveCards(_ p: Places) {
        // The player and the gear keep their place within the centre view. Its page reports new places if its size changed.
        if let s = stageWindow, s.frame != p.stage {
            let old = s.frame
            for w in [controlsWindow, gearWindow, recordWindow].compactMap({ $0 }) {
                w.setFrameOrigin(NSPoint(x: p.stage.minX + w.frame.minX - old.minX, y: p.stage.maxY - (old.maxY - w.frame.minY)))
            }
            s.setFrame(p.stage, display: true)
        }
        if let c = cardsWindow {
            let h = min(c.frame.height, p.cards.height)
            c.setFrame(NSRect(x: p.cards.minX, y: p.cards.maxY - h, width: p.cards.width, height: h), display: true)
        }
        calWindow?.setFrame(p.calendar, display: true)
    }

    // MARK: Playlists
    /// The list opens above the player, only while it is needed.
    func openLists() {
        guard listsWindow == nil, let c = controlsWindow?.frame, let s = stageWindow?.frame else { return }
        let w = min(340, s.width), p = emptyPanel(NSRect(x: c.midX - w / 2, y: c.maxY + 8, width: w, height: 60), above: 3)
        p.alphaValue = 0      // shown once its page reports its height
        p.setAccessibilityLabel(S("lists"))
        listsWindow = p
        let web = makeWeb("lists", p.frame)
        listsWeb = web; p.contentView = web
        p.makeKeyAndOrderFront(nil)
        // Pressing anywhere else closes it. The player keeps it open, so that its button can close it.
        listsWatch = [NotificationCenter.default.addObserver(forName: NSWindow.didResignKeyNotification, object: p, queue: .main) { [weak self] _ in
            guard let self, self.controlsWindow?.frame.contains(NSEvent.mouseLocation) != true else { return }
            self.closeLists()
        }]
        if let m = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown], handler: { [weak self] _ in self?.closeLists() }) { listsWatch.append(m) }
    }
    func closeLists() {
        guard let p = listsWindow else { return }
        for (i, w) in listsWatch.enumerated() { if i == 0 { NotificationCenter.default.removeObserver(w) } else { NSEvent.removeMonitor(w) } }
        listsWatch = []; listsWindow = nil
        if let web = listsWeb { drop(web) }
        listsWeb = nil; p.orderOut(nil)
    }
    var listsSpace: CGFloat { min(420, (stageWindow?.frame.maxY ?? 0) - (listsWindow?.frame.minY ?? 0)) }
    func handleLists(_ cmd: String, _ body: [String: Any], _ web: WKWebView) {
        let id = body["id"] as? String ?? ""
        switch cmd {
        case "ready": send(["type": "lists", "items": playlists.items.map(\.json), "max": listsSpace], to: [web])
        case "listsSize":
            guard let p = listsWindow, let h = (body["h"] as? NSNumber)?.doubleValue, h.isFinite else { return }
            p.setFrame(NSRect(x: p.frame.minX, y: p.frame.minY, width: p.frame.width, height: min(max(h, 60), listsSpace)), display: true)
            p.alphaValue = 1
        case "addList":
            playlists.add(body["link"] as? String ?? "") { [weak self, weak web] added, error in
                guard let self, let web, web === self.listsWeb else { return }
                var m: [String: Any] = ["type": "listAdded", "items": self.playlists.items.map(\.json)]
                if let added { m["id"] = added }
                if let error { m["error"] = S(error) }
                self.send(m, to: [web])
            }
        case "renameList": playlists.rename(id, body["name"] as? String ?? "")
        case "removeList": playlists.remove(id)
        case "moveList": if let by = (body["by"] as? NSNumber)?.intValue, abs(by) == 1 { playlists.move(id, by: by) }
        case "playList":
            guard let p = playlists.items.first(where: { $0.id == id }) else { return }
            send(["type": "listNote", "text": S("listStarting")], to: [web])
            playlistPlayer.keep = { [weak self] in self?.spotifyApp.flatMap(WindowKeeper.init) }
            playlistPlayer.play(p) { [weak self, weak web] r in
                guard let self else { return }
                self.refreshSpotify()
                guard let web, web === self.listsWeb else { return }
                switch r {
                case .playing, .opened: self.closeLists()
                case .denied: self.send(["type": "listNote", "text": S("spotifyDenied")], to: [web])
                case .missing: self.send(["type": "listNote", "text": S("spotifyMissing")], to: [web])
                }
            }
        default: break
        }
    }

    static let gearSize: CGFloat = 36
    func makeGear(_ f: NSRect) -> NSWindow {
        let b = GearButton(frame: NSRect(origin: .zero, size: f.size))
        b.image = NSImage(systemSymbolName: "gearshape.fill", accessibilityDescription: S("settings"))?.withSymbolConfiguration(.init(pointSize: 14, weight: .regular))
        b.isBordered = false; b.imagePosition = .imageOnly; b.contentTintColor = .white; b.wantsLayer = true
        b.alphaValue = 0.5; b.toolTip = S("settings")
        b.target = self; b.action = #selector(openMenu(_:))
        let p = emptyPanel(f, above: 2)
        p.contentView = b
        p.orderFront(nil)
        return p
    }
    /// Shown once the centre view reports where the record is.
    func makeRecord() -> NSWindow {
        let v = RecordView(), p = emptyPanel(.zero, above: 2, solid: false)
        v.toolTip = S("volumeHint")
        v.hover = { [weak self] in self?.toStage(["type": "record", "over": $0]) }
        v.begin = { [weak self] in if let self { self.volume.begin(self.volumeTarget) } }
        v.drag = { [weak self] in self?.volume.drag($0) }
        v.end = { [weak self] in self?.volume.end() }
        v.step = { [weak self] in if let self { self.volume.step($0, self.volumeTarget) } }
        v.value = { [weak self] in self?.volume.level.map { Int($0.rounded()) } }
        volume.onChange = { [weak self, weak v] s in
            var m: [String: Any] = ["type": "volume", "held": s.held, "turn": s.turn, "note": s.target == .mac ? S("macVolume") : ""]
            if let l = s.level { m["level"] = l }
            if s.failed { m["note"] = S(s.target == .mac ? "volumeFixed" : "volumeFailed") }
            self?.toStage(m)
            v?.setAccessibilityLabel(S(s.target == .mac ? "macVolume" : "volume"))
            if let v { NSAccessibility.post(element: v, notification: .valueChanged) }
        }
        v.setAccessibilityLabel(S("volume"))
        p.contentView = v
        return p
    }
    func toStage(_ m: [String: Any]) { if let stageWeb { send(m, to: [stageWeb]) } }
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
    func emptyPanel(_ f: NSRect, above: Int, solid: Bool = true) -> DeskPanel {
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
        if solid { p.ignoresMouseEvents = false }
        return p
    }

    /// Places only the calendar again. While it is open, the centre view keeps just the time and a one-line player.
    func placeCalendar() {
        closeLists()
        if let w = calWeb { drop(w) }
        calWindow?.orderOut(nil)
        calWindow = nil; calWeb = nil; range = nil
        push(["type": "picked", "day": 0, "events": []])
        if !defaults.bool(forKey: "calendarOff"), let p = places { (calWindow, calWeb) = makePanel("calendar", p.calendar) }
        push(settings)
    }
    func showCalendar(_ on: Bool) { defaults.set(!on, forKey: "calendarOff"); placeCalendar(); findLyrics() }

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
        let hour = Calendar.current.component(.hour, from: Date()), day = background == "sky" && (5..<20).contains(hour)
        let key = "\(background) \(day) \(side) \(live) \(p.screen) \(p.stage) \(defaults.string(forKey: "coverURL") ?? "")"
        guard key != lookKey else { return }
        lookKey = key
        let w = p.screen.width, x0 = p.screen.minX
        let zones = Look.Zones(cards: (p.cards.minX - x0)...(p.cards.maxX - x0), stage: (p.stage.minX - x0)...(p.stage.maxX - x0), width: w, iconsRight: side == "left")
        var look = Look(), cover = ""
        if background == "own" { look.glass = 0.6 }
        else if background == "sky" { look.veil = day ? 0.46 : 0.2 }
        else if background == "cover", let d = defaults.data(forKey: "cover"), let g = Look.grid(d) {
            look = Look.solve(g, p.screen.size, zones, calm: !live)
            cover = "data:image/png;base64," + d.base64EncodedString()
            if let c = Look.average(d) { baseColor = c; backgrounds.values.forEach { $0.window.backgroundColor = c } }
        }
        func rgb(_ c: Look.RGB) -> [Double] { [c.x, c.y, c.z].map { ($0 * 255).rounded() } }
        lookID += 1
        let filter = live ? [1.1, 1] : [0.65, look.light ? 0.72 : 1]       // saturation and brightness
        latest["look"] = ["type": "look", "id": lookID, "cover": cover, "filter": filter, "light": look.light, "veil": look.veil]
        nextShow = ["type": "show", "id": lookID, "light": look.light, "ink": rgb(look.ink), "fill": rgb(look.fill), "glass": look.glass]
        // Every display loads the picture first. Then all pages change together.
        let webs = backgrounds.values.filter { $0.window.isVisible }.map(\.web)
        waiting = Set(webs.map(ObjectIdentifier.init))
        send(latest["look"]!, to: backgrounds.values.map(\.web))
        if webs.isEmpty { return showLook() }
        let id = lookID
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak self] in if self?.lookID == id { self?.showLook() } }
    }
    func showLook() {
        guard let m = nextShow else { return }
        let wait = 0.6 - Date().timeIntervalSince(shownAt)      // when songs are skipped quickly, start at most one change every 0.6 seconds
        if wait > 0 {
            let id = lookID
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in if self?.lookID == id { self?.showLook() } }
            return
        }
        nextShow = nil; shownAt = Date()
        push(m)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) { [weak self] in self?.tintGear(animated: true) }      // together with the text
    }
    func tintGear(animated: Bool) {
        guard let b = gearWindow?.contentView as? GearButton, let c = latest["show"]?["ink"] as? [Double] else { return }
        let color = NSColor(srgbRed: c[0] / 255, green: c[1] / 255, blue: c[2] / 255, alpha: 1)
        guard b.contentTintColor != color else { return }
        if animated { let t = CATransition(); t.type = .fade; t.duration = 0.6; b.layer?.add(t, forKey: "tint") }
        b.contentTintColor = color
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
        // The script text stays the same and the message is an argument: WebKit keeps memory for every new script text.
        for w in webs { w.callAsyncJavaScript("window.deck?.update(JSON.parse(m))", arguments: ["m": s], in: nil, in: .page, completionHandler: nil) }
    }

    func handle(_ cmd: String, _ body: [String: Any], from web: WKWebView?) {
        if let web, web === listsWeb, cmd != "closeLists" { handleLists(cmd, body, web); if cmd != "ready" { return } }
        switch cmd {
        // On the next turn, because closing removes the web view that sent the message.
        case "closeLists": DispatchQueue.main.async { self.closeLists() }
        case "lists": if listsWindow == nil { openLists() } else { closeLists() }
        case "ready":
            latest["settings"] = settings
            if latest["music"] != nil { latest["music"] = musicMessage() }   // use the current playback position
            for m in latest.values { push(m, to: web) }
        case "loaded":
            guard let web, body["id"] as? Int == lookID, waiting.remove(ObjectIdentifier(web)) != nil, waiting.isEmpty else { return }
            showLook()
        case "painted": backgrounds.values.first { $0.web === web }?.window.alphaValue = 1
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
            if let l = listsWindow { l.setFrameOrigin(NSPoint(x: l.frame.minX, y: c.frame.maxY + 8)) }
        case "record":
            guard web === stageWeb, let s = stageWindow?.frame, let w = recordWindow, let view = w.contentView as? RecordView else { return }
            let v = ["cx", "cy", "r", "left"].compactMap { (body[$0] as? NSNumber)?.doubleValue }
            guard v.count == 4, v.allSatisfy({ $0.isFinite }), v[2] > 0 else { view.cancel(); w.orderOut(nil); return }
            let r = NSRect(x: s.minX + v[3], y: s.maxY - v[1] - v[2], width: v[0] + v[2] - v[3], height: v[2] * 2).intersection(s)
            guard r.width > 0, r.height > 0 else { view.cancel(); w.orderOut(nil); return }
            w.setFrame(r, display: true)
            view.setShape(center: NSPoint(x: s.minX + v[0] - r.minX, y: s.maxY - v[1] - r.minY), radius: v[2], left: 0)
            if !w.isVisible { w.orderFront(nil) }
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
        case "playpause", "next", "prev": closeLists(); control(cmd)
        case "shuffle": if shown == .spotify, let on = body["on"] as? Bool { closeLists(); spotify("set shuffling to \(on)") }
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
    /// Called off the main thread. Asking a closed Spotify would open it.
    func spotifyVolume() -> Int? {
        guard spotifyRunning else { return nil }
        return Int(runScript("tell application id \"\(spotifyID)\" to get sound volume").out.trimmingCharacters(in: .whitespacesAndNewlines))
    }
    func setSpotifyVolume(_ v: Int) {
        if spotifyRunning { _ = runScript("tell application id \"\(spotifyID)\" to set sound volume to \(v)") }
    }
    /// Resumes the app used last if it is still there, otherwise Spotify (opening it first if needed).
    func playMusic() {
        if shown == .other, sources.other != nil { return control("playpause") }
        if spotifyRunning { return spotify("play") }
        launchSpotify { [weak self] in self?.spotify("play") }
    }
    func launchSpotify(_ ready: @escaping () -> Void) {
        guard let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: spotifyID) else { return }
        let c = NSWorkspace.OpenConfiguration(); c.activates = false
        NSWorkspace.shared.openApplication(at: u, configuration: c) { _, _ in
            DispatchQueue.main.asyncAfter(deadline: .now() + 4, execute: ready)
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
        findLyrics()      // first, so that lines of the song before never meet the new position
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
    /// Lyrics for the song on screen, unless they are turned off or the large calendar covers them.
    func findLyrics() {
        guard lyricsOn, live, !calendarOn else { return lyrics.show(nil) }
        if shown == .other, let t = sources.other {
            return lyrics.show(Song(title: t.title, artist: t.artist, album: t.album, seconds: Int((t.durationMs / 1000).rounded()), video: true))
        }
        let m = sources.spotify
        lyrics.show(Song(title: m["name"] as? String ?? "", artist: m["artist"] as? String ?? "", album: m["album"] as? String ?? "",
                         seconds: Int((Double(m["duration"] as? Int ?? 0) / 1000).rounded())))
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
          set h to ""
          try
            if shuffling enabled then set h to shuffling as string
          end try
          return s & z & (name of t) & z & (artist of t) & z & (album of t) & z & c & z & (duration of t) & z & (((player position) * 1000) as integer) & z & h
        end tell
        """
        scriptQueue.async { [weak self] in
            guard let self else { return }
            let r = self.runScript(src)
            var m: [String: Any] = ["type": "music", "state": "stopped"]
            let f = r.out.trimmingCharacters(in: .newlines).components(separatedBy: "\u{1F}")
            if r.err.contains("-1743") { m["state"] = "denied" }
            else if f.count == 8 {
                m = ["type": "music", "state": f[0], "name": f[1], "artist": f[2], "album": f[3],
                     "artwork": f[4], "duration": Int(f[5]) ?? 0, "position": Int(f[6]) ?? 0]
                // Left out when Spotify doesn't allow a change, so the button is hidden.
                if ["true", "false"].contains(f[7]) { m["shuffle"] = f[7] == "true" }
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
        let chosen = defaults.string(forKey: "display") ?? "", now = displays()
        if now.count > 1 || !chosen.isEmpty {
            let d = sub(S("display"))
            add(d, S("mainDisplay"), #selector(setDisplay(_:)), "", on: chosen.isEmpty)
            for (n, x) in now.enumerated() where !x.uuid.isEmpty {
                let twin = now.filter { $0.name == x.name }.count > 1
                add(d, twin ? "\(x.name) (\(n + 1))" : x.name, #selector(setDisplay(_:)), x.uuid, on: x.uuid == chosen)
            }
            if !chosen.isEmpty, !now.contains(where: { $0.uuid == chosen }) {
                let i = NSMenuItem(title: "\(defaults.string(forKey: "displayName") ?? "") (\(S("notConnected")))", action: nil, keyEquivalent: "")
                i.state = .on; d.addItem(i)
            }
        }
        add(m, S("bigCalendar"), #selector(toggleCalendarView), on: calendarOn)
        add(m, S("lyrics"), #selector(toggleLyrics), on: lyricsOn)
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
    @objc func setBackground(_ i: NSMenuItem) { defaults.set(i.representedObject as? String, forKey: "background"); layoutWindows() }
    @objc func setSide(_ i: NSMenuItem) { defaults.set(i.representedObject as? String, forKey: "side"); layoutWindows() }
    @objc func setDisplay(_ i: NSMenuItem) {
        defaults.set(i.representedObject as? String, forKey: "display"); defaults.set(i.title, forKey: "displayName")
        layoutWindows()
    }
    @objc func toggleCalendarView() { showCalendar(!calendarOn) }
    @objc func toggleLyrics() { defaults.set(!lyricsOn, forKey: "lyricsOn"); push(settings); findLyrics() }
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
