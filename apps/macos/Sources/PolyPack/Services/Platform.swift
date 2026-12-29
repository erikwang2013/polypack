import Foundation

/// Host-aware onboarding helpers: recommended targets, probe status/description,
/// install-command extraction and human-readable target labels.
enum Platform {
    static let hostOS = "macos"

    static func catalogHostToken(_ hostOS: String = Platform.hostOS) -> String {
        hostOS == "windows" ? "win" : hostOS
    }

    /// Targets buildable on this host (used to tell missing vs optional probes apart).
    static func hostCapableTargets(_ hostOS: String = Platform.hostOS) -> [String] {
        var out = [hostOS, "web", "android"]
        if hostOS == "macos" { out.append("ios") }
        return out
    }

    /// 2–3 recommended targets: the host itself + Web, plus Android when ready.
    static func recommendedTargets(hostOS: String = Platform.hostOS, readyTargets: [String]) -> [String] {
        var out: [String] = []
        if hostOS != "web" { out.append(hostOS) }
        out.append("web")
        if readyTargets.contains("android") && !out.contains("android") { out.append("android") }
        return out
    }

    static func selectableTargets(declared: [String], catalog: TargetsCatalog?, hostOS: String = Platform.hostOS) -> [String] {
        if !declared.isEmpty { return declared }
        guard let catalog = catalog else { return [] }
        let token = catalogHostToken(hostOS)
        return catalog.targets
            .filter { $0.tier <= 1 && $0.hosts.contains(token) }
            .map { $0.id }
    }

    static func defaultChecked(selectable: [String], recommended: [String]) -> [String] {
        let picked = recommended.filter { selectable.contains($0) }
        if !picked.isEmpty { return picked }
        if let first = selectable.first { return [first] }
        return []
    }

    enum ProbeStatus: Equatable { case found, missing, optional }

    static func probeStatus(_ probe: ProbeItem, hostOS: String = Platform.hostOS) -> ProbeStatus {
        if probe.found != nil { return .found }
        if probe.requiredFor.isEmpty { return .missing }
        let capable = hostCapableTargets(hostOS)
        return probe.requiredFor.contains(where: { capable.contains($0) }) ? .missing : .optional
    }

    static func probeDescription(_ id: String) -> (zh: String, en: String)? {
        switch id {
        case "rust": return ("Rust 工具链（rustc / cargo），用于编译核心与命令行产物。", "Rust toolchain (rustc / cargo) that compiles the core and CLI outputs.")
        case "android-sdk": return ("Android SDK，用于构建 Android 应用包。", "Android SDK used to build Android packages.")
        case "android-ndk": return ("Android NDK，用于编译原生库。", "Android NDK used to compile native libraries.")
        case "harmonyos-sdk": return ("HarmonyOS SDK，用于构建 HarmonyOS 应用。", "HarmonyOS SDK used to build HarmonyOS apps.")
        case "xcode": return ("Xcode，macOS / iOS / watchOS 的编译工具链（仅 macOS 宿主）。", "Xcode toolchain for macOS / iOS / watchOS (macOS hosts only).")
        case "msvc": return ("MSVC 生成工具，Windows 桌面包的编译工具链（仅 Windows 宿主）。", "MSVC build tools for Windows desktop packages (Windows hosts only).")
        case "emsdk": return ("Emscripten SDK，Web 目标编译 WASM 所需。", "Emscripten SDK needed for Web (WASM) targets.")
        case "qnx-sdp": return ("QNX SDP，构建 QNX 目标所需。", "QNX SDP needed for QNX targets.")
        case "node": return ("Node.js，用于运行前端构建工具（Vite）。", "Node.js used to run frontend build tooling (Vite).")
        case "vite": return ("Vite，前端 UI 打包工具。", "Vite frontend bundler.")
        case "java": return ("Java 运行时，Android 打包工具链需要。", "Java runtime needed by Android packaging tools.")
        default: return nil
        }
    }

    static func probePriority(_ id: String) -> Int {
        let order = ["rust", "android-sdk", "android-ndk", "harmonyos-sdk", "xcode", "msvc", "emsdk", "qnx-sdp", "node", "vite", "java"]
        return order.firstIndex(of: id) ?? order.count
    }

    /// Missing probes: required first, then priority order, then id.
    static func missingPriority(probes: [ProbeItem], hostOS: String = Platform.hostOS) -> [String] {
        let missing = probes.filter { $0.found == nil }
        let sorted = missing.sorted { a, b in
            let aOptional = probeStatus(a, hostOS: hostOS) == .optional
            let bOptional = probeStatus(b, hostOS: hostOS) == .optional
            if aOptional != bOptional { return !aOptional && bOptional }
            let pa = probePriority(a.id)
            let pb = probePriority(b.id)
            if pa != pb { return pa < pb }
            return a.id < b.id
        }
        return sorted.map { $0.id }
    }

    /// Extract a copyable install command from a probe note: backtick content first,
    /// else a `git clone <url>` fragment.
    static func extractInstallCommand(_ note: String) -> String? {
        let text = note.trimmingCharacters(in: .whitespacesAndNewlines)
        if let open = text.firstIndex(of: "`") {
            let rest = text[text.index(after: open)...]
            if let close = rest.firstIndex(of: "`") {
                let command = rest[..<close].trimmingCharacters(in: .whitespacesAndNewlines)
                if !command.isEmpty { return command }
            }
        }
        guard let range = text.range(of: "git clone ") else { return nil }
        let prefixLen = "git clone ".count
        let rest = text[range.lowerBound...]
        var end = rest.endIndex
        var idx = rest.index(rest.startIndex, offsetBy: prefixLen)
        while idx < rest.endIndex {
            let ch = rest[idx]
            if ch.isWhitespace || "）)，。；、】".contains(ch) {
                end = idx
                break
            }
            idx = rest.index(after: idx)
        }
        var command = String(rest[rest.startIndex..<end]).trimmingCharacters(in: .whitespacesAndNewlines)
        while let last = command.last, last == "." || last == "," { command.removeLast() }
        return command.count > prefixLen ? command : nil
    }

    static func targetDescription(_ id: String) -> (zh: String, en: String)? {
        switch id {
        case "web": return ("生成可直接托管的静态站点。", "Builds a static site you can host anywhere.")
        case "linux": return ("生成 AppImage / deb 安装包。", "Builds an AppImage / deb installer.")
        case "macos": return ("生成 macOS .app / dmg 安装包。", "Builds a macOS .app / dmg installer.")
        case "windows": return ("生成 Windows msi 安装包。", "Builds a Windows msi installer.")
        case "android": return ("生成 Android AAB / APK 安装包。", "Builds an Android AAB / APK package.")
        case "ios": return ("生成 iOS .ipa 安装包。", "Builds an iOS .ipa package.")
        case "harmonyos": return ("生成 HarmonyOS .hap 应用包。", "Builds a HarmonyOS .hap package.")
        case "watchos": return ("生成 watchOS 伴生应用（实验，需要 Xcode）。", "Builds a watchOS companion app (experimental; requires Xcode).")
        case "wearos": return ("生成 Wear OS 应用包。", "Builds a Wear OS package.")
        case "tvos": return ("生成 tvOS 应用包。", "Builds a tvOS package.")
        case "tizen-tv": return ("生成 Tizen TV 应用包。", "Builds a Tizen TV package.")
        default: return nil
        }
    }

    static func targetLabel(_ id: String) -> String {
        switch id {
        case "web": return "Web"
        case "linux": return "Linux"
        case "macos": return "macOS"
        case "windows": return "Windows"
        case "android": return "Android"
        case "ios": return "iOS"
        case "harmonyos": return "HarmonyOS"
        case "watchos": return "watchOS"
        case "wearos": return "Wear OS"
        case "tvos": return "tvOS"
        default: return id
        }
    }

    static func artifactsDir(_ root: URL) -> URL {
        root.appendingPathComponent(".polypack", isDirectory: true).appendingPathComponent("packages", isDirectory: true)
    }

    static func expandTildePath(_ path: String) -> String {
        (path as NSString).expandingTildeInPath
    }

    /// `18.4 MB` style byte formatting.
    static func formatBytes(_ bytes: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(min(bytes, UInt64(Int64.max))), countStyle: .file)
    }
}
