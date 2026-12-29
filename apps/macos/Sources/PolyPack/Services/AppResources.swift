import Foundation

/// Runtime resources bundled via SwiftPM (`Bundle.module`) with a DEBUG-only
/// fallback to the repository checkout, so `swift run` and `swift test` work
/// before an .app bundle is assembled.
enum AppResources {
    static func url(named name: String, ext: String) -> URL? {
        if let url = Bundle.module.url(forResource: name, withExtension: ext, subdirectory: "Resources") {
            return url
        }
        if let url = Bundle.module.url(forResource: name, withExtension: ext) {
            return url
        }
        #if DEBUG
        for candidate in repoCandidates(name: name, ext: ext) where FileManager.default.fileExists(atPath: candidate.path) {
            return candidate
        }
        #endif
        return nil
    }

    static func data(named name: String, ext: String) -> Data? {
        guard let url = url(named: name, ext: ext) else { return nil }
        return try? Data(contentsOf: url)
    }

    #if DEBUG
    /// `apps/macos/Sources/PolyPack/Services/AppResources.swift` → repository root.
    static var repoRootURL: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<6 {
            url = url.deletingLastPathComponent()
        }
        return url
    }

    static func repoCandidates(name: String, ext: String) -> [URL] {
        let root = repoRootURL
        return [
            root.appendingPathComponent("apps/macos/Sources/PolyPack/Resources/\(name).\(ext)"),
            root.appendingPathComponent("apps/shared/\(name).\(ext)")
        ]
    }
    #endif
}
