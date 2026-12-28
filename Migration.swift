import Foundation

/// The app had another name before its first release. Copies to-dos and settings saved under that name once, and never changes the originals.
enum Migration {
    static func run(support: URL = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0], defaults: UserDefaults = .standard,
                    oldFolder: String = "OneulDesk", oldDomain: String = "local.oneul.desk", folder: String = "Tunepaper") {
        guard !defaults.bool(forKey: "migrated") else { return }
        let old = support.appendingPathComponent(oldFolder + "/todos.json"), new = support.appendingPathComponent(folder + "/todos.json"), files = FileManager.default
        if files.fileExists(atPath: old.path), !files.fileExists(atPath: new.path) {
            do {
                try files.createDirectory(at: new.deletingLastPathComponent(), withIntermediateDirectories: true)
                try files.copyItem(at: old, to: new)
            } catch { NSLog("Could not copy earlier to-dos: \(error)"); return }      // try again at the next launch
        }
        for (k, v) in defaults.persistentDomain(forName: oldDomain) ?? [:] where defaults.object(forKey: k) == nil { defaults.set(v, forKey: k) }
        defaults.set(true, forKey: "migrated")
    }
}
