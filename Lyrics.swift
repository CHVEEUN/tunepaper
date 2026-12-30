import Foundation

/// Finds lyrics with times for the song on screen, from lrclib.net. Nothing is sent while lyrics are turned off.
struct Song: Equatable {
    var title = "", artist = "", album = "", seconds = 0
    var video = false          // from an app other than Spotify, where the title may be a video title
}

final class Lyrics {
    struct Line: Equatable { var ms: Int, text: String }
    var onChange: (([Line]) -> Void)?
    private(set) var song: Song?
    private var found: [(song: Song, lines: [Line])] = [], session = 0, heldUntil = Date.distantPast
    private let get: (URL, @escaping (Int, Data, Double?) -> Void) -> Void
    private let later: (Double, @escaping () -> Void) -> Void

    init(get: @escaping (URL, @escaping (Int, Data, Double?) -> Void) -> Void = Lyrics.download,
         later: @escaping (Double, @escaping () -> Void) -> Void = { DispatchQueue.main.asyncAfter(deadline: .now() + $0, execute: $1) }) {
        self.get = get; self.later = later
    }

    /// nil when lyrics are off or no song is on screen.
    func show(_ s: Song?) {
        guard s != song else { return }
        song = s; session += 1
        let lines = found.first { $0.song == s }?.lines
        onChange?([])
        if let lines { let now = session; return later(0) { [weak self] in if self?.session == now { self?.onChange?(lines) } } }
        guard let s else { return }
        look(s, Self.requests(s), session, wait: 0.8)      // songs skipped quickly are never looked up
    }
    /// Asks one question at a time, and the next only if the one before found nothing.
    private func look(_ s: Song, _ urls: [URL], _ now: Int, wait: Double, tries: Int = 0) {
        later(max(wait, heldUntil.timeIntervalSinceNow)) { [weak self] in
            guard let self, self.session == now else { return }
            guard let url = urls.first else { return self.finish(s, []) }
            self.get(url) { [weak self] status, data, retry in
                guard let self else { return }
                if status == 429 || status == 503 {      // the server says how long to wait
                    self.heldUntil = Date().addingTimeInterval(min(max(retry ?? 30, 1), 3600) * Double.random(in: 1...1.3))
                }
                guard self.session == now else { return }
                if status == 200, let lines = Self.pick(data, s) { return self.finish(s, lines) }
                if status == 200 || status == 404 || status == 400 { return self.look(s, Array(urls.dropFirst()), now, wait: 0.4) }
                if tries < 3 { self.look(s, urls, now, wait: 20 * Double(tries + 1), tries: tries + 1) }      // no network, for example
            }
        }
    }
    private func finish(_ s: Song, _ lines: [Line]) {
        found.append((s, lines)); if found.count > 40 { found.removeFirst() }
        if !lines.isEmpty { onChange?(lines) }
    }

    static func download(_ url: URL, _ done: @escaping (Int, Data, Double?) -> Void) {
        var r = URLRequest(url: url, timeoutInterval: 20)
        let info = Bundle.main.infoDictionary
        r.setValue("\(info?["CFBundleName"] as? String ?? "LyricsTest") v\(info?["CFBundleShortVersionString"] as? String ?? "0")", forHTTPHeaderField: "User-Agent")
        URLSession.shared.dataTask(with: r) { d, a, _ in
            let h = a as? HTTPURLResponse, data = (d?.count ?? 0) < 8_000_000 ? d ?? Data() : Data()
            DispatchQueue.main.async { done(h?.statusCode ?? 0, data, h?.value(forHTTPHeaderField: "Retry-After").flatMap(Double.init)) }
        }.resume()
    }

    // MARK: What to ask
    static func requests(_ s: Song) -> [URL] {
        guard !s.title.isEmpty, (30...3600).contains(s.seconds) else { return [] }
        func url(_ path: String, _ q: [(String, String)]) -> URL? {
            var c = URLComponents(string: "https://lrclib.net/api/" + path)!
            c.queryItems = q.filter { !$0.1.isEmpty }.map { URLQueryItem(name: $0.0, value: $0.1) }
            c.percentEncodedQuery = c.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")      // a plain + would mean a space
            return c.url
        }
        let byAlbum = s.album.isEmpty ? nil : url("search", [("q", trim(s.album + " " + (guests(s.title).first ?? "")))])
        if !s.video {
            let short = plain(s.title)
            return [url("get", [("track_name", s.title), ("artist_name", s.artist), ("album_name", s.album), ("duration", "\(s.seconds)")]),
                    url("search", [("track_name", short), ("artist_name", firstArtist(s.artist))]),
                    url("search", [("track_name", short)]), byAlbum].compactMap { $0 }
        }
        // Titles of ordinary videos are not sent: only those that look like a song.
        guard let (artist, title) = names(s) else { return [] }
        return [url("search", [("track_name", title), ("artist_name", artist)]), url("search", [("q", artist + " " + title)]), byAlbum].compactMap { $0 }
    }
    /// The artist and the song in a video title, or nil if it doesn't look like a song.
    static func names(_ s: Song) -> (artist: String, title: String)? {
        guard (60...900).contains(s.seconds) else { return nil }
        let channel = s.artist.replacingOccurrences(of: #"\s*-\s*Topic$|\s*VEVO$"#, with: "", options: [.regularExpression, .caseInsensitive])
        // YouTube Music and music players give an album. Artist channels made by YouTube end in "- Topic".
        if !s.album.isEmpty || s.artist.hasSuffix("- Topic") { return channel.isEmpty ? nil : (firstArtist(channel), plain(s.title)) }
        let marked = s.title.range(of: #"\b(m/?v|music video|official (audio|video)|lyrics?|visuali[sz]er)\b|뮤직비디오|뮤비|가사"#, options: [.regularExpression, .caseInsensitive]) != nil
        guard marked || channel != s.artist else { return nil }
        let t = trim(s.title.replacingOccurrences(of: #"\s*[\(\[【（][^\)\]】）]*[\)\]】）]"#, with: "", options: .regularExpression).replacingOccurrences(of: "–", with: "-").replacingOccurrences(of: #"\b(official\s+)?(m/?v|music video|audio|video|lyrics?( video)?|visuali[sz]er)\b|뮤직비디오|뮤비|가사"#, with: "", options: [.regularExpression, .caseInsensitive]))
        let parts = t.components(separatedBy: " - ").map(trim).filter { !$0.isEmpty }
        if parts.count >= 2 { return (firstArtist(parts[0]), plain(parts[1])) }
        return t.isEmpty || channel.isEmpty ? nil : (channel, plain(t))
    }
    static func trim(_ s: String) -> String { s.trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "-–—|_'\"‘’“”"))) }
    /// The title without additions such as (feat. …), [MV] or - Remastered 2011.
    static func plain(_ s: String) -> String {
        var t = s.replacingOccurrences(of: "–", with: "-").replacingOccurrences(of: "—", with: "-")
        for p in [#"\s*[\(\[【（][^\)\]】）]*[\)\]】）]"#, #"\s+-\s+[^-]*\b(remaster(ed)?|version|edit|mix|live|mono|stereo|from)\b.*$"#, #"\s+(feat|ft)\.?\s.*$"#] {
            t = t.replacingOccurrences(of: p, with: "", options: [.regularExpression, .caseInsensitive])
        }
        t = trim(t.replacingOccurrences(of: #"\s+"#, with: " ", options: .regularExpression))
        return t.isEmpty ? s : t
    }
    static func firstArtist(_ s: String) -> String { trim(s.components(separatedBy: CharacterSet(charactersIn: ",&;(")).first ?? s) }

    /// The names after "feat." in a title.
    static func guests(_ title: String) -> [String] {
        guard let r = title.range(of: #"\b(feat|ft)\b\.?\s*[^\)\]]+"#, options: [.regularExpression, .caseInsensitive]) else { return [] }
        return title[r].replacingOccurrences(of: #"^(feat|ft)\b\.?\s*"#, with: "", options: [.regularExpression, .caseInsensitive])
            .replacingOccurrences(of: " of ", with: ",").components(separatedBy: CharacterSet(charactersIn: ",&")).map(trim).filter { !$0.isEmpty }
    }

    // MARK: What came back
    static func key(_ s: String) -> String {
        String(String.UnicodeScalarView(s.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive], locale: nil).precomposedStringWithCanonicalMapping.unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) }))
    }
    /// The best record that is surely this song. The length must match, or the lines would come at the wrong time.
    static func pick(_ data: Data, _ s: Song) -> [Line]? {
        let j = try? JSONSerialization.jsonObject(with: data), exact = j is [String: Any]
        let all = (j as? [[String: Any]]) ?? (j as? [String: Any]).map { [$0] } ?? []
        let mine = s.video ? names(s) : (firstArtist(s.artist), plain(s.title))
        guard let mine else { return nil }
        let title = key(mine.1), artist = key(mine.0)
        var best: (off: Double, lines: [Line])?
        for r in all {
            guard let text = r["syncedLyrics"] as? String, let sec = (r["duration"] as? NSNumber)?.doubleValue else { continue }
            let off = abs(sec - Double(s.seconds)), who = key(r["artistName"] as? String ?? "")
            if !exact {
                guard key(plain(r["trackName"] as? String ?? "")) == title, !title.isEmpty else { continue }
                let same = !who.isEmpty && !artist.isEmpty && (who.contains(artist) || artist.contains(who))
                // The same artist may be written in Korean here and in English there. Then the length has to match closely.
                guard same || (latin(who) != latin(artist) && off <= 1) else { continue }
            }
            guard off <= 3, off < best?.off ?? .infinity else { continue }
            let lines = parse(text)
            if lines.count > 1 { best = (off, lines) }
        }
        return best?.lines ?? (exact ? nil : translated(all, s, title: title, artist: artist))
    }
    /// The same song under a title in another language: same album and length. Refused when another song on the album could be meant.
    static func translated(_ all: [[String: Any]], _ s: Song, title: String, artist: String) -> [Line]? {
        let album = key(s.album), with = guests(s.title).map(key).filter { !$0.isEmpty }
        guard !album.isEmpty, !title.isEmpty else { return nil }
        var names: Set<String> = [], lines: [Line]?, rival = false, best = Double.infinity
        for r in all {
            let full = r["trackName"] as? String ?? "", name = key(plain(full)), by = r["artistName"] as? String ?? "", who = key(by)
            guard key(r["albumName"] as? String ?? "") == album, let sec = (r["duration"] as? NSNumber)?.doubleValue, name != title, !name.isEmpty else { continue }
            let off = abs(sec - Double(s.seconds))
            guard off <= 1, !who.isEmpty, !artist.isEmpty, who.contains(artist) || artist.contains(who) || latin(who) != latin(artist) else { continue }
            let shared = with.contains { key(full + by).contains($0) }
            if !with.isEmpty, !shared { continue }      // other guests: another song
            // A different title in the same script is another song of the same length.
            if latin(name) == latin(title) { rival = true; continue }
            names.insert(name)
            if off < best, let t = r["syncedLyrics"] as? String { let l = parse(t); if l.count > 1 { best = off; lines = l } }
        }
        return names.count == 1 && !rival ? lines : nil
    }
    static func latin(_ s: String) -> Bool { s.unicodeScalars.allSatisfy { $0.value < 0x250 } }

    /// LRC text: [mm:ss.xx] before each line, sometimes several, and sometimes an [offset:ms] tag.
    static func parse(_ text: String) -> [Line] {
        var out: [Line] = [], offset = 0
        let tag = try! NSRegularExpression(pattern: #"^\s*\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]"#)
        for raw in text.components(separatedBy: .newlines).prefix(2000) {
            if let r = raw.range(of: #"^\s*\[offset:\s*[+-]?\d{1,6}\s*\]"#, options: [.regularExpression, .caseInsensitive]) {
                offset = Int(raw[r].filter { "-0123456789".contains($0) }) ?? 0; continue
            }
            var rest = raw, times: [Int] = []
            while let m = tag.firstMatch(in: rest, range: NSRange(rest.startIndex..., in: rest)) {
                func part(_ i: Int) -> String { Range(m.range(at: i), in: rest).map { String(rest[$0]) } ?? "" }
                let f = part(3)
                times.append((Int(part(1))! * 60 + Int(part(2))!) * 1000 + (Int(f.padding(toLength: 3, withPad: "0", startingAt: 0)) ?? 0))
                rest = String(rest[Range(m.range, in: rest)!.upperBound...])
            }
            let line = rest.replacingOccurrences(of: #"<\d+:\d+(\.\d+)?>"#, with: "", options: .regularExpression).trimmingCharacters(in: .whitespaces)
            out += times.map { Line(ms: $0, text: String(line.prefix(200))) }
        }
        // A positive offset means the lines come earlier.
        return out.map { Line(ms: max(0, $0.ms - offset), text: $0.text) }.enumerated().sorted { ($0.element.ms, $0.offset) < ($1.element.ms, $1.offset) }.map(\.element)
    }
}
