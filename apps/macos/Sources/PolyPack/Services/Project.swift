import Foundation

/// Just enough TOML to read `polypack.toml` summaries without a dependency.
/// The CLI remains the source of truth for validation and all edits.
struct MiniToml {
    private(set) var sections: Set<String> = []
    private(set) var scalars: [String: String] = [:]
    private(set) var stringArrays: [String: [String]] = [:]
    private(set) var declaredTargets: [String] = []
    private(set) var pluginIds: [String] = []

    var hasPackage: Bool { sections.contains("package") }
    var hasWorkspace: Bool {
        sections.contains("workspace") || sections.contains { $0.hasPrefix("workspace.") }
    }

    func string(_ section: String, _ key: String) -> String {
        scalars["\(section).\(key)"] ?? ""
    }

    static func parse(_ text: String) -> MiniToml {
        var toml = MiniToml()
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        var currentSection = ""
        var index = 0
        while index < lines.count {
            let line = stripComment(lines[index]).trimmingCharacters(in: .whitespacesAndNewlines)
            index += 1
            if line.isEmpty { continue }
            if line.hasPrefix("[[") {
                if let end = line.range(of: "]]") {
                    let start = line.index(line.startIndex, offsetBy: 2)
                    let name = String(line[start..<end.lowerBound]).trimmingCharacters(in: .whitespaces)
                    currentSection = name
                    toml.sections.insert(name)
                    if name == "plugins" { toml.pluginIds.append("") }
                }
                continue
            }
            if line.hasPrefix("[") {
                if let end = line.firstIndex(of: "]") {
                    let name = String(line[line.index(after: line.startIndex)..<end]).trimmingCharacters(in: .whitespaces)
                    currentSection = name
                    toml.sections.insert(name)
                    if name.hasPrefix("targets.") {
                        let rest = String(name.dropFirst("targets.".count))
                        if let first = rest.split(separator: ".").first {
                            let id = String(first).trimmingCharacters(in: .whitespaces)
                            if !id.isEmpty && !toml.declaredTargets.contains(id) {
                                toml.declaredTargets.append(id)
                            }
                        }
                    }
                }
                continue
            }
            guard let eq = firstEqualsOutsideQuotes(line) else { continue }
            let key = String(line[..<eq]).trimmingCharacters(in: .whitespaces)
            var value = String(line[line.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
            if key.isEmpty { continue }
            if value.hasPrefix("["), !arrayClosed(value) {
                while index < lines.count {
                    let next = stripComment(lines[index]).trimmingCharacters(in: .whitespacesAndNewlines)
                    index += 1
                    value += " " + next
                    if arrayClosed(value) { break }
                }
            }
            if currentSection == "plugins" {
                if key == "id", let id = unquote(value), !id.isEmpty, let last = toml.pluginIds.indices.last, toml.pluginIds[last].isEmpty {
                    toml.pluginIds[last] = id
                }
                continue
            }
            if currentSection == "targets" && !toml.declaredTargets.contains(key) {
                toml.declaredTargets.append(key)
            }
            if currentSection == "workspace" && key == "members" {
                toml.stringArrays["workspace.members"] = parseStringArray(value)
                continue
            }
            if let scalar = unquote(value) {
                toml.scalars["\(currentSection).\(key)"] = scalar
            }
        }
        return toml
    }

    static func pluginIds(in text: String) -> [String] {
        parse(text).pluginIds.filter { !$0.isEmpty }
    }

    // MARK: - Line helpers

    static func stripComment(_ line: String) -> String {
        var quote: Character?
        let chars = Array(line)
        var i = 0
        while i < chars.count {
            let ch = chars[i]
            if let q = quote {
                if q == "\"" && ch == "\\" {
                    i += 2
                    continue
                }
                if ch == q { quote = nil }
            } else if ch == "\"" || ch == "'" {
                quote = ch
            } else if ch == "#" {
                return String(chars[0..<i])
            }
            i += 1
        }
        return line
    }

    static func firstEqualsOutsideQuotes(_ line: String) -> String.Index? {
        var quote: Character?
        var idx = line.startIndex
        while idx < line.endIndex {
            let ch = line[idx]
            if let q = quote {
                if q == "\"" && ch == "\\" {
                    idx = line.index(after: idx)
                    if idx < line.endIndex { idx = line.index(after: idx) }
                    continue
                }
                if ch == q { quote = nil }
            } else if ch == "\"" || ch == "'" {
                quote = ch
            } else if ch == "=" {
                return idx
            }
            idx = line.index(after: idx)
        }
        return nil
    }

    static func arrayClosed(_ value: String) -> Bool {
        var quote: Character?
        var depth = 0
        var sawOpen = false
        let chars = Array(value)
        var i = 0
        while i < chars.count {
            let ch = chars[i]
            if let q = quote {
                if q == "\"" && ch == "\\" {
                    i += 2
                    continue
                }
                if ch == q { quote = nil }
            } else if ch == "\"" || ch == "'" {
                quote = ch
            } else if ch == "[" {
                depth += 1
                sawOpen = true
            } else if ch == "]" {
                depth -= 1
            }
            i += 1
        }
        return sawOpen && depth <= 0
    }

    static func unquote(_ value: String) -> String? {
        let chars = Array(value)
        guard chars.count >= 2 else { return nil }
        let first = chars[0]
        let last = chars[chars.count - 1]
        if first == "\"", last == "\"" {
            return unescapeBasic(String(chars[1..<(chars.count - 1)]))
        }
        if first == "'", last == "'" {
            return String(chars[1..<(chars.count - 1)])
        }
        return nil
    }

    static func unescapeBasic(_ text: String) -> String {
        var out = ""
        let chars = Array(text)
        var i = 0
        while i < chars.count {
            if chars[i] == "\\", i + 1 < chars.count {
                switch chars[i + 1] {
                case "n": out.append("\n")
                case "t": out.append("\t")
                case "r": out.append("\r")
                case "\\": out.append("\\")
                case "\"": out.append("\"")
                default: out.append(chars[i + 1])
                }
                i += 2
            } else {
                out.append(chars[i])
                i += 1
            }
        }
        return out
    }

    static func parseStringArray(_ value: String) -> [String] {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("["), trimmed.hasSuffix("]") else { return [] }
        let inner = Array(trimmed.dropFirst().dropLast())
        var items: [String] = []
        var i = 0
        while i < inner.count {
            let ch = inner[i]
            if ch == "\"" || ch == "'" {
                let quote = ch
                var buf = ""
                i += 1
                while i < inner.count {
                    let c = inner[i]
                    if quote == "\"" && c == "\\" && i + 1 < inner.count {
                        let next = inner[i + 1]
                        if next == "n" { buf.append("\n") } else if next == "t" { buf.append("\t") } else { buf.append(next) }
                        i += 2
                        continue
                    }
                    if c == quote {
                        i += 1
                        break
                    }
                    buf.append(c)
                    i += 1
                }
                items.append(buf)
            } else {
                i += 1
            }
        }
        return items
    }
}

/// Read-only config summary of an opened project.
struct ConfigSummary: Equatable {
    var configPath: URL
    var root: URL
    var isWorkspace: Bool
    var packageName: String
    var packageVersion: String
    var uiFramework: String
    var uiEntry: String
    var coreCrate: String
    var declaredTargets: [String]
    var workspaceMembers: [String]
}

struct OpenedProject: Equatable {
    var configPath: URL
    var root: URL
    var summary: ConfigSummary
    var pluginIds: [String]
    var configText: String
}

enum ProjectService {
    static let configFileName = "polypack.toml"

    /// Open a folder (or a file directly): reads `<dir>/polypack.toml`.
    static func openFolder(_ dir: URL) throws -> OpenedProject {
        var isDirectory: ObjCBool = false
        if FileManager.default.fileExists(atPath: dir.path, isDirectory: &isDirectory), !isDirectory.boolValue {
            return try openConfig(dir)
        }
        let config = dir.appendingPathComponent(configFileName)
        if !FileManager.default.fileExists(atPath: config.path) {
            throw ServiceError(
                zh: "文件夹 \(dir.path) 中没有 \(configFileName)。请选择包含配置文件的工程目录，或使用「打开配置文件…」。",
                en: "No \(configFileName) in \(dir.path). Choose a project folder that contains a config file, or use \"Open config file…\"."
            )
        }
        return try openConfig(config)
    }

    /// Open an explicit config file path (any file name).
    static func openConfig(_ path: URL) throws -> OpenedProject {
        var isDirectory: ObjCBool = false
        if FileManager.default.fileExists(atPath: path.path, isDirectory: &isDirectory), isDirectory.boolValue {
            return try openFolder(path)
        }
        let configURL = absolutePath(path)
        let text: String
        do {
            text = try String(contentsOf: configURL, encoding: .utf8)
        } catch {
            throw ServiceError(
                zh: "无法读取配置 \(configURL.path)：\(error.localizedDescription)",
                en: "Cannot read config \(configURL.path): \(error.localizedDescription)"
            )
        }
        let toml = MiniToml.parse(text)
        let root = configURL.deletingLastPathComponent()
        let summary = summarize(configURL: configURL, root: root, toml: toml)
        return OpenedProject(
            configPath: configURL,
            root: root,
            summary: summary,
            pluginIds: toml.pluginIds.filter { !$0.isEmpty },
            configText: text
        )
    }

    static func summarize(configURL: URL, root: URL, toml: MiniToml) -> ConfigSummary {
        let members = toml.stringArrays["workspace.members"] ?? []
        // Same rule as the CLI: top-level `[workspace]` table without `[package]`.
        if toml.hasWorkspace && !toml.hasPackage {
            return ConfigSummary(
                configPath: configURL,
                root: root,
                isWorkspace: true,
                packageName: "",
                packageVersion: "",
                uiFramework: "",
                uiEntry: "",
                coreCrate: "",
                declaredTargets: [],
                workspaceMembers: members
            )
        }
        return ConfigSummary(
            configPath: configURL,
            root: root,
            isWorkspace: false,
            packageName: toml.string("package", "name"),
            packageVersion: toml.string("package", "version"),
            uiFramework: toml.string("ui", "framework"),
            uiEntry: toml.string("ui", "entry"),
            coreCrate: toml.string("core", "crate"),
            declaredTargets: toml.declaredTargets,
            workspaceMembers: []
        )
    }

    static func absolutePath(_ url: URL) -> URL {
        if FileManager.default.fileExists(atPath: url.path) {
            return url.resolvingSymlinksInPath().standardizedFileURL
        }
        if url.path.hasPrefix("/") { return url.standardizedFileURL }
        let cwd = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
        return cwd.appendingPathComponent(url.path).standardizedFileURL
    }
}

/// Workspace member directory containment: rejects absolute paths, `..` escapes
/// and symlink escapes (mirrors `apps/linux/src/workspace.rs`).
enum Workspace {
    static func memberRelative(_ member: String) throws -> String {
        let trimmed = member.trimmingCharacters(in: .whitespacesAndNewlines)
        let chars = Array(trimmed)
        let driveLetter = chars.count >= 2 && chars[0].isASCII && chars[0].isLetter && chars[1] == ":"
        if trimmed.hasPrefix("/") || trimmed.hasPrefix("\\") || driveLetter {
            throw ServiceError(
                zh: "工作区成员路径必须是相对路径：\(trimmed)",
                en: "Workspace member path must be relative: \(trimmed)"
            )
        }
        var parts: [String] = []
        for component in trimmed.split(separator: "/", omittingEmptySubsequences: true) {
            let part = String(component)
            if part == "." { continue }
            if part == ".." {
                guard !parts.isEmpty else {
                    throw ServiceError(
                        zh: "工作区成员路径越出工作区根：\(trimmed)",
                        en: "Workspace member path escapes the workspace root: \(trimmed)"
                    )
                }
                parts.removeLast()
                continue
            }
            parts.append(part)
        }
        if parts.isEmpty {
            throw ServiceError(
                zh: "工作区成员路径不能为空",
                en: "Workspace member path must not be empty"
            )
        }
        return parts.joined(separator: "/")
    }

    static func resolveMember(root: URL, member: String) throws -> URL {
        let relative = try memberRelative(member)
        let fm = FileManager.default
        let rootCanon = root.resolvingSymlinksInPath().standardizedFileURL
        var rootIsDir: ObjCBool = false
        guard fm.fileExists(atPath: rootCanon.path, isDirectory: &rootIsDir), rootIsDir.boolValue else {
            throw ServiceError(
                zh: "无法解析工作区根 \(root.path)",
                en: "Cannot resolve workspace root \(root.path)"
            )
        }
        let joined = rootCanon.appendingPathComponent(relative)
        var joinedIsDir: ObjCBool = false
        guard fm.fileExists(atPath: joined.path, isDirectory: &joinedIsDir) else {
            throw ServiceError(
                zh: "工作区成员目录不可用 \(member)",
                en: "Workspace member directory is unavailable: \(member)"
            )
        }
        let canonical = joined.resolvingSymlinksInPath().standardizedFileURL
        guard isInside(canonical, root: rootCanon) else {
            throw ServiceError(
                zh: "工作区成员越出工作区根：\(member)",
                en: "Workspace member escapes the workspace root: \(member)"
            )
        }
        guard joinedIsDir.boolValue else {
            throw ServiceError(
                zh: "工作区成员不是目录：\(member)",
                en: "Workspace member is not a directory: \(member)"
            )
        }
        return canonical
    }

    static func memberDirs(root: URL, members: [String]) -> [URL] {
        members.compactMap { try? resolveMember(root: root, member: $0) }
    }

    static func memberConfigPath(root: URL, raw: String) -> URL? {
        guard let dir = try? resolveMember(root: root, member: raw) else { return nil }
        let config = dir.appendingPathComponent(ProjectService.configFileName)
        return FileManager.default.fileExists(atPath: config.path) ? config : nil
    }

    static func memberConfigText(root: URL, raw: String) -> String? {
        guard let path = memberConfigPath(root: root, raw: raw) else { return nil }
        return try? String(contentsOf: path, encoding: .utf8)
    }

    static func memberDeclaredTargets(root: URL, raw: String) -> [String] {
        guard let text = memberConfigText(root: root, raw: raw) else { return [] }
        return MiniToml.parse(text).declaredTargets
    }

    static func memberPluginIds(root: URL, raw: String) -> [String] {
        guard let text = memberConfigText(root: root, raw: raw) else { return [] }
        return MiniToml.pluginIds(in: text)
    }

    /// Valid workspace members in declaration order (unresolvable members dropped).
    static func memberChoices(root: URL, members: [String]) -> [WorkspaceMemberChoice] {
        members.compactMap { raw in
            guard let dir = try? resolveMember(root: root, member: raw) else { return nil }
            let id = HistoryService.workspaceMemberId(raw)
            let text = memberConfigText(root: root, raw: raw)
            let toml = text.map { MiniToml.parse($0) }
            return WorkspaceMemberChoice(
                id: id,
                raw: raw,
                root: dir,
                configPath: dir.appendingPathComponent(ProjectService.configFileName),
                hasConfig: text != nil,
                declaredTargets: toml?.declaredTargets ?? [],
                pluginIds: text.map { MiniToml.pluginIds(in: $0) } ?? []
            )
        }
    }
}

struct WorkspaceMemberChoice: Identifiable, Equatable, Hashable {
    let id: String
    let raw: String
    let root: URL
    let configPath: URL
    let hasConfig: Bool
    let declaredTargets: [String]
    let pluginIds: [String]

    static func isInside(_ candidate: URL, root: URL) -> Bool {
        let candidateParts = candidate.standardizedFileURL.pathComponents
        let rootParts = root.standardizedFileURL.pathComponents
        return candidateParts.count >= rootParts.count && Array(candidateParts.prefix(rootParts.count)) == rootParts
    }
}
