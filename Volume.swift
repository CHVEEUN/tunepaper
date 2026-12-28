import AppKit
import AudioToolbox
import CoreAudio

/// One volume, from 0 to 100. `read` returns nil when the volume cannot be changed.
struct VolumePort { var read: () -> Int?, write: (Int) -> Void }

/// The record behind the cover works as a volume knob. It changes Spotify's own volume, or the Mac's volume for other apps.
final class VolumeControl {
    enum Target { case spotify, mac }
    struct State { var target: Target, held: Bool, level: Int?, failed: Bool, turn: Double }      // turn: how far the edge of the record has moved up, in points
    var onChange: ((State) -> Void)?
    private let ports: [Target: VolumePort], queue = DispatchQueue(label: "volume")
    private(set) var target = Target.mac, level: Double?
    private var held = false, failed = false, reading = false, session = 0, moved = 0.0, start = 0.0, past = 0.0, usedAt = Date.distantPast
    private var next: [Target: Int] = [:], busy = false, written: [Target: Int] = [:]
    static let pointsPerStep = 2.0      // dragging by 200 points covers the whole range

    init(_ ports: [Target: VolumePort]) { self.ports = ports }

    /// Reads the current volume first, so it never jumps. Movement until the answer arrives is added afterwards.
    func begin(_ t: Target, held h: Bool = true) {
        session += 1; target = t; held = h; failed = false; moved = 0; past = 0; level = nil; reading = true
        let now = session
        // A value still on its way is newer than what a read would return.
        if busy || next[t] != nil, let v = written[t] { return ready(v) }
        guard let port = ports[t] else { return ready(nil) }
        queue.async { [weak self] in
            let v = port.read()
            DispatchQueue.main.async { if let self, self.session == now { self.ready(v) } }
        }
    }
    private func ready(_ v: Int?) {
        reading = false; usedAt = Date()
        guard var v else { failed = true; return report() }
        if written[target] == v + 1 { v += 1 }      // Spotify can report one less than what was set
        level = Double(min(max(v, 0), 100)); start = level!
        change(moved)
    }
    /// Up is positive.
    func drag(_ points: Double) { change(points / Self.pointsPerStep) }
    /// For the keyboard and VoiceOver.
    func step(_ by: Double, _ t: Target) {
        if t != target || held || !(reading || level != nil && Date().timeIntervalSince(usedAt) < 2) { begin(t, held: false) }
        change(by)
    }
    func end() {
        guard held else { return }
        held = false; report()
    }
    private func change(_ by: Double) {
        usedAt = Date()
        guard let old = level else { moved += by; return }
        let new = min(max(old + by, 0), 100); level = new
        if old + by != new { past += old + by - new } else { past *= 0.8 }
        if Int(new.rounded()) != Int(old.rounded()) { next[target] = Int(new.rounded()); flush() }
        report()
    }
    /// One command at a time. Values that arrive meanwhile replace each other, so only the latest is sent and the last one always is.
    private func flush() {
        guard !busy, let (t, v) = next.first, let port = ports[t] else { return }
        next[t] = nil; written[t] = v; busy = true
        queue.async { [weak self] in
            port.write(v)
            DispatchQueue.main.async { self?.busy = false; self?.flush() }
        }
    }
    /// Follows the volume, so the record stops at 0 and 100 and only gives a little when pulled further.
    private var turn: Double { level.map { ($0 - start + 5 * tanh(past / 25)) * Self.pointsPerStep } ?? 0 }
    private func report() {
        if reading { return }
        onChange?(State(target: target, held: held, level: level.map { Int($0.rounded()) }, failed: failed, turn: turn))
    }
}

/// The volume of the default output device. Some, such as many monitors, have none to set.
final class MacVolume {
    private var device = AudioObjectID(kAudioObjectUnknown)
    var port: VolumePort { VolumePort(read: read, write: write) }
    private func address(_ s: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioDevicePropertyScopeOutput) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress(mSelector: s, mScope: scope, mElement: kAudioObjectPropertyElementMain)
    }
    private func settable(_ a: AudioObjectPropertyAddress) -> Bool {
        var a = a, yes = DarwinBoolean(false)
        return AudioObjectHasProperty(device, &a) && AudioObjectIsPropertySettable(device, &a, &yes) == noErr && yes.boolValue
    }
    private func value<T>(_ id: AudioObjectID, _ a: AudioObjectPropertyAddress, _ v: T) -> T? {
        var a = a, v = v, n = UInt32(MemoryLayout<T>.size)
        return withUnsafeMutablePointer(to: &v, { AudioObjectGetPropertyData(id, &a, 0, nil, &n, $0) }) == noErr ? v : nil
    }
    private func put<T>(_ a: AudioObjectPropertyAddress, _ v: T) {
        var a = a, v = v
        _ = withUnsafePointer(to: &v) { AudioObjectSetPropertyData(device, &a, 0, nil, UInt32(MemoryLayout<T>.size), $0) }
    }
    private var volume: AudioObjectPropertyAddress { address(kAudioHardwareServiceDeviceProperty_VirtualMainVolume) }
    private var mute: AudioObjectPropertyAddress { address(kAudioDevicePropertyMute) }
    private var muted: Bool { value(device, mute, UInt32(0)) == 1 }

    /// Remembers the device, so a change of speakers while dragging does not carry the volume over.
    func read() -> Int? {
        guard let d = value(AudioObjectID(kAudioObjectSystemObject), address(kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal), AudioObjectID(0)), d != 0 else { return nil }
        device = d
        guard settable(volume), let v = value(d, volume, Float32(0)) else { return nil }
        return muted ? 0 : Int((v * 100).rounded())
    }
    func write(_ v: Int) {
        put(volume, Float32(v) / 100)
        if v > 0, muted, settable(mute) { put(mute, UInt32(0)) }
    }
}

/// Lies over the part of the record that shows and takes the mouse there. The centre view draws the record.
final class RecordView: NSView {
    var hover: ((Bool) -> Void)?, begin: (() -> Void)?, drag: ((Double) -> Void)?, end: (() -> Void)?, step: ((Double) -> Void)?, value: (() -> Int?)?
    private(set) var over = false, dragging = false
    private var y = 0.0
    var shape = NSBezierPath() { didSet { needsDisplay = true } }

    /// macOS passes clicks on fully clear pixels to the desktop, so this shade, too faint to see, is what makes the shape react.
    override func draw(_ r: NSRect) { NSColor.black.withAlphaComponent(0.02).setFill(); shape.fill() }
    /// The record, cut off at the edge of the cover.
    func setShape(center: NSPoint, radius: CGFloat, left: CGFloat) {
        let p = NSBezierPath(), dx = min(max(left - center.x, -radius), radius), a = acos(dx / radius) * 180 / .pi
        if dx <= -radius { p.appendOval(in: NSRect(x: center.x - radius, y: center.y - radius, width: radius * 2, height: radius * 2)) }
        else { p.appendArc(withCenter: center, radius: radius, startAngle: -a, endAngle: a); p.close() }
        shape = p
    }
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.filter { $0.owner === self }.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self, userInfo: nil))
    }
    private func set(_ on: Bool) { if on != over { over = on; hover?(on) } }
    private func look(_ e: NSEvent) { if !dragging { set(shape.contains(convert(e.locationInWindow, from: nil))) } }
    override func mouseEntered(with e: NSEvent) { look(e) }
    override func mouseMoved(with e: NSEvent) { look(e) }
    override func mouseExited(with e: NSEvent) { if !dragging { set(false) } }
    override func acceptsFirstMouse(for e: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }
    override func mouseDown(with e: NSEvent) { dragging = true; y = e.locationInWindow.y; set(true); begin?() }
    override func mouseDragged(with e: NSEvent) {
        guard dragging else { return }
        let now = e.locationInWindow.y; drag?(now - y); y = now
    }
    override func mouseUp(with e: NSEvent) { guard dragging else { return }; dragging = false; end?(); look(e) }
    /// The record went away, perhaps in the middle of a drag.
    func cancel() { if dragging { dragging = false; end?() }; set(false) }

    override var acceptsFirstResponder: Bool { true }
    override func keyDown(with e: NSEvent) {
        switch e.keyCode {
        case 126, 124: step?(5)
        case 125, 123: step?(-5)
        default: super.keyDown(with: e)
        }
    }
    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .slider }
    override func accessibilityHelp() -> String? { S("volumeHint") }
    override func accessibilityMinValue() -> Any? { 0 }
    override func accessibilityMaxValue() -> Any? { 100 }
    override func accessibilityValue() -> Any? { value?() }
    override func accessibilityPerformIncrement() -> Bool { step?(5); return true }
    override func accessibilityPerformDecrement() -> Bool { step?(-5); return true }
}
