import Foundation

/// Reads open pull requests through GitHub CLI (gh). gh handles the sign-in token; this app never reads or stores it. Read only.
final class PullRequests {
    var onChange: (([String: Any]) -> Void)?
    private let queue = DispatchQueue(label: "github")
    private let find: () -> String?
    private var busy = false, lists: [String: Any]?

    init(find: @escaping () -> String? = PullRequests.gh) { self.find = find }
    static func gh() -> String? {
        ["/opt/homebrew/bin/gh", "/usr/local/bin/gh", "/opt/local/bin/gh", NSHomeDirectory() + "/.local/bin/gh"].first { FileManager.default.isExecutableFile(atPath: $0) }
    }
    static let query = """
    query { mine: search(query: "is:open is:pr author:@me archived:false sort:updated-desc", type: ISSUE, first: 20) { issueCount nodes { ...p } }
     review: search(query: "is:open is:pr review-requested:@me archived:false sort:updated-desc", type: ISSUE, first: 20) { issueCount nodes { ...p } } }
    fragment p on PullRequest { title url number isDraft reviewDecision mergeable repository { name nameWithOwner }
     commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } }
    """

    func refresh() {
        guard !busy else { return }
        busy = true
        queue.async { [self] in
            let m = load()
            DispatchQueue.main.async { self.busy = false; self.onChange?(m) }
        }
    }
    private func load() -> [String: Any] {
        guard let path = find() else { lists = nil; return ["type": "prs", "state": "missing"] }
        let p = Process(), out = Pipe()
        p.executableURL = URL(fileURLWithPath: path)
        p.arguments = ["api", "graphql", "-f", "query=" + Self.query]
        p.environment = ProcessInfo.processInfo.environment.filter { ["HOME", "USER", "LOGNAME", "TMPDIR"].contains($0.key) }
            .merging(["PATH": "/usr/bin:/bin", "GH_PROMPT_DISABLED": "1", "GH_NO_UPDATE_NOTIFIER": "1", "NO_COLOR": "1"]) { $1 }
        p.standardInput = FileHandle.nullDevice; p.standardOutput = out; p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { return failed() }
        let stop = DispatchWorkItem { if p.isRunning { p.terminate() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + 20, execute: stop)
        let data = out.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit(); stop.cancel()
        if p.terminationStatus == 4 { lists = nil; return ["type": "prs", "state": "login"] }      // gh: sign-in needed
        guard p.terminationStatus == 0, let l = Self.parse(data) else { return failed() }
        lists = l
        return l.merging(["type": "prs", "state": "ok", "stale": false]) { $1 }
    }
    /// After a failure, keep the last list and mark it as out of date.
    private func failed() -> [String: Any] {
        lists.map { $0.merging(["type": "prs", "state": "ok", "stale": true]) { $1 } } ?? ["type": "prs", "state": "error"]
    }
    static func parse(_ data: Data) -> [String: Any]? {
        guard let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any], let d = o["data"] as? [String: Any],
              let mine = list(d["mine"]), let review = list(d["review"]) else { return nil }
        return ["mine": mine.0, "mineCount": mine.1, "review": review.0, "reviewCount": review.1]
    }
    private static func list(_ any: Any?) -> ([[String: Any]], Int)? {
        guard let s = any as? [String: Any], let nodes = s["nodes"] as? [Any] else { return nil }
        let rows = nodes.compactMap { n -> [String: Any]? in
            guard let n = n as? [String: Any], let title = n["title"] as? String, let url = n["url"] as? String, link(url) != nil, let number = n["number"] as? Int else { return nil }
            let repo = n["repository"] as? [String: Any], review = n["reviewDecision"] as? String
            let commit = (((n["commits"] as? [String: Any])?["nodes"] as? [[String: Any]])?.first)?["commit"] as? [String: Any]
            let ci = (commit?["statusCheckRollup"] as? [String: Any])?["state"] as? String
            let status = n["isDraft"] as? Bool == true ? "prDraft" : n["mergeable"] as? String == "CONFLICTING" ? "prConflict"
                : ["CHANGES_REQUESTED": "prChanges", "APPROVED": "prApproved", "REVIEW_REQUIRED": "prWaiting"][review ?? ""] ?? ""
            return ["title": String(title.prefix(300)), "url": url, "number": number, "repo": repo?["name"] as? String ?? "", "full": repo?["nameWithOwner"] as? String ?? "", "status": status,
                    "ci": ["SUCCESS": "ciOK", "FAILURE": "ciFail", "ERROR": "ciFail", "PENDING": "ciRun", "EXPECTED": "ciRun"][ci ?? ""] ?? "ciNone"]
        }
        return (rows, max(rows.count, s["issueCount"] as? Int ?? 0))
    }
    /// Opens https addresses on github.com only.
    static func link(_ s: String) -> URL? {
        guard let u = URL(string: s), u.scheme == "https", u.host == "github.com", u.user == nil, u.port == nil else { return nil }
        return u
    }
}
