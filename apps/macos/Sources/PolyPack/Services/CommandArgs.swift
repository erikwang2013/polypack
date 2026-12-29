import Foundation

/// Pure argv builders for the main CLI commands (no `--json`; Sidecar appends it).
/// Mirrors `apps/linux/src/{build_plan,new_project,publish/args,release/args,retry,history,deploy}.rs`.

struct BuildPlan: Equatable {
    var config: String = ""
    var profile: String = "local"
    var targets: [String] = []
    var allReachable = false
    var workspace = false
    var app: String?
}

enum CommandArgs {
    // MARK: - Build

    static func buildArgs(_ plan: BuildPlan) -> [String] {
        var args = ["build", "--config", plan.config]
        if let app = plan.app, !app.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            args.append(contentsOf: ["--app", app])
        } else if plan.workspace {
            args.append("--workspace")
        }
        if plan.allReachable {
            args.append(contentsOf: ["--target", "all"])
        } else {
            for target in plan.targets where !target.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                args.append(contentsOf: ["--target", target])
            }
        }
        let profile = plan.profile.trimmingCharacters(in: .whitespacesAndNewlines)
        args.append(contentsOf: ["--profile", profile.isEmpty ? "local" : profile])
        return args
    }

    static func equivalentCommand(_ plan: BuildPlan) -> String {
        (["polypack"] + buildArgs(plan).map { shellQuote($0) }).joined(separator: " ")
    }

    static func shellQuote(_ value: String) -> String {
        let bare = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_./:=@+-")
        if !value.isEmpty, value.unicodeScalars.allSatisfy({ bare.contains($0) }) {
            return value
        }
        return "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    // MARK: - Init / new project

    enum Template: String, CaseIterable {
        case app
        case watchos

        var defaultName: String { self == .app ? "polypack-app" : "polypack-watch" }
        var defaultVersion: String { "0.1.0" }

        var files: [String] {
            switch self {
            case .app:
                return [
                    ".gitignore", "README.md", "polypack.toml", "core/Cargo.toml", "core/src/main.rs",
                    "ui/index.html", "ui/main.jsx", "ui/package.json", "ui/tokens.css", "ui/vite.config.js",
                    "ui/public/icon.svg", "ui/public/sw.js"
                ]
            case .watchos:
                return [
                    ".gitignore", "README.md", "polypack.toml", "WatchApp/PolyPackWatch.swift",
                    "WatchApp/ContentView.swift", "WatchApp/CoreBridge.swift", "WatchApp/WatchConnectivity.swift",
                    "WatchApp/Info.plist", "PolyPackWatch.xcodeproj/project.pbxproj",
                    "PolyPackWatch.xcodeproj/xcshareddata/xcschemes/PolyPackWatch.xcscheme"
                ]
            }
        }
    }

    static func nameError(_ name: String) -> ServiceError? {
        if name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return ServiceError(zh: "请输入项目名称", en: "Project name is required")
        }
        let allowed = Set(" -_.+()")
        if let bad = name.first(where: { ch in
            ch.unicodeScalars.contains { CharacterSet.controlCharacters.contains($0) }
                || !(ch.isLetter || ch.isNumber || allowed.contains(ch))
        }) {
            return ServiceError(
                zh: "名称含不允许的字符 \(bad.debugDescription)（仅允许字母数字与空格 - _ . + ( )）",
                en: "Name contains a disallowed character \(bad.debugDescription) (letters, digits and space - _ . + ( ) only)"
            )
        }
        if name.trimmingCharacters(in: .whitespacesAndNewlines) != name {
            return ServiceError(zh: "名称不得含首尾空白", en: "Name must not have leading or trailing whitespace")
        }
        if name.hasPrefix(".") || name.hasPrefix("-") || name.hasSuffix(".") || name.hasSuffix("-") {
            return ServiceError(zh: "名称不得以 . 或 - 开头或结尾", en: "Name must not start or end with . or -")
        }
        return nil
    }

    static func versionError(_ version: String) -> ServiceError? {
        if version.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return ServiceError(zh: "请输入版本号", en: "Version is required")
        }
        if !versionIsValid(version) {
            return ServiceError(
                zh: "版本号须为 主.次.补丁（可选 -预发布 / +构建）",
                en: "Version must be MAJOR.MINOR.PATCH (optional -prerelease / +build)"
            )
        }
        return nil
    }

    static func versionIsValid(_ version: String) -> Bool {
        let core = version.split(whereSeparator: { $0 == "-" || $0 == "+" }).first.map(String.init) ?? version
        let parts = core.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3, parts.allSatisfy({ !$0.isEmpty && $0.allSatisfy { $0.isASCII && $0.isNumber } }) else {
            return false
        }
        return version.allSatisfy { ch in
            (ch.isASCII && (ch.isLetter || ch.isNumber)) || ch == "." || ch == "-" || ch == "+"
        }
    }

    static func targetDirError(_ dir: String) -> ServiceError? {
        if dir.isEmpty {
            return ServiceError(zh: "请选择保存位置", en: "Choose a save location")
        }
        var isDir: ObjCBool = false
        if FileManager.default.fileExists(atPath: dir, isDirectory: &isDir), !isDir.boolValue {
            return ServiceError(zh: "目标路径已存在但不是文件夹", en: "Target path exists and is not a directory")
        }
        return nil
    }

    static func conflicts(dir: String, template: Template) -> [String] {
        template.files.filter { FileManager.default.fileExists(atPath: URL(fileURLWithPath: dir).appendingPathComponent($0).path) }
    }

    static func initArgs(template: Template, name: String, version: String, dir: String, force: Bool) -> [String] {
        var args = ["init", "--target", template.rawValue, "--name", name, "--version", version]
        if force { args.append("--force") }
        args.append(dir)
        return args
    }

    struct InitReport: Equatable {
        var target: String
        var root: String
        var packageName: String
        var packageVersion: String
        var files: [String]

        static func fromEvents(_ events: [JSONValue]) -> InitReport? {
            guard let event = events.reversed().first(where: { $0["event"]?.stringValue == "init" }) else { return nil }
            guard let files = event["files"]?.arrayValue else { return nil }
            return InitReport(
                target: event.str("target"),
                root: event.str("root"),
                packageName: event["package"]?["name"]?.stringValue ?? "",
                packageVersion: event["package"]?["version"]?.stringValue ?? "",
                files: files.compactMap { $0.stringValue }
            )
        }
    }

    // MARK: - Publish

    enum MaterialsMode: Equatable {
        case none
        case metadataDir(root: String, locale: String)
        case materialsFile(path: String)
    }

    struct PublishInput: Equatable {
        var config: String
        var target: String
        var channel: String
        var appid: String
        var version: String
        var description: String
        var package: String?
        /// Env var name (e.g. `POLYPACK_WECHAT_CRED`); the value never enters argv.
        var credentialEnv: String?
        var materials: MaterialsMode = .none
        var apiBase: String?
        var dryRun: Bool
    }

    private static func pushOpt(_ args: inout [String], _ flag: String, _ value: String?) {
        guard let value = value?.trimmingCharacters(in: .whitespacesAndNewlines), !value.isEmpty else { return }
        args.append(contentsOf: [flag, value])
    }

    static func credentialRef(envVar: String) -> String {
        "env:\(envVar.trimmingCharacters(in: .whitespacesAndNewlines))"
    }

    static func publishArgs(_ input: PublishInput) -> [String] {
        var args = ["publish", "--config", input.config, "--target", input.target.trimmingCharacters(in: .whitespacesAndNewlines)]
        pushOpt(&args, "--channel", input.channel)
        args.append(contentsOf: ["--appid", input.appid.trimmingCharacters(in: .whitespacesAndNewlines)])
        args.append(contentsOf: ["--version", input.version.trimmingCharacters(in: .whitespacesAndNewlines)])
        pushOpt(&args, "--description", input.description)
        pushOpt(&args, "--package", input.package)
        if let env = input.credentialEnv?.trimmingCharacters(in: .whitespacesAndNewlines), !env.isEmpty {
            args.append(contentsOf: ["--credential", credentialRef(envVar: env)])
        }
        switch input.materials {
        case .none:
            break
        case .metadataDir(let root, let locale):
            args.append(contentsOf: ["--metadata-dir", root])
            pushOpt(&args, "--metadata-locale", locale)
        case .materialsFile(let path):
            args.append(contentsOf: ["--materials", path])
        }
        pushOpt(&args, "--api-base", input.apiBase)
        if input.dryRun { args.append("--dry-run") }
        return args
    }

    static func checkMetadataArgs(config: String, channel: String, metadataRoot: String) -> [String] {
        [
            "publish", "--config", config, "--check-metadata", "--channel",
            channel.trimmingCharacters(in: .whitespacesAndNewlines), "--metadata-dir", metadataRoot
        ]
    }

    // MARK: - Release / update

    struct ReleaseInput: Equatable {
        var config: String
        var targets: [String] = []
        var repo = ""
        var globalCredential = ""
        var targetCredentials: [(String, String)] = []
        var dryRun = false
        var changed = false
    }

    static func releaseArgs(_ input: ReleaseInput) -> [String] {
        var args = ["release", "--config", input.config]
        for target in input.targets where !target.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            args.append(contentsOf: ["--target", target.trimmingCharacters(in: .whitespacesAndNewlines)])
        }
        pushOpt(&args, "--repo", input.repo)
        pushOpt(&args, "--credential", input.globalCredential)
        for (target, reference) in input.targetCredentials {
            let t = target.trimmingCharacters(in: .whitespacesAndNewlines)
            let r = reference.trimmingCharacters(in: .whitespacesAndNewlines)
            if !t.isEmpty && !r.isEmpty { args.append(contentsOf: ["--credential", "\(t)=\(r)"]) }
        }
        if input.dryRun { args.append("--dry-run") }
        if input.changed { args.append("--changed") }
        return args
    }

    struct UpdateManifestInput: Equatable {
        var channel = ""
        var version = ""
        var notes = ""
        var baseUrl = ""
        var platform = ""
        var arch = ""
        var packageDir = ""
        var artifact = ""
        var artifactSignature = ""
        var output = ""
        var credential = ""
        var pubDate = ""
    }

    static func updateManifestArgs(_ input: UpdateManifestInput) -> [String] {
        var args = [
            "update", "manifest",
            "--channel", input.channel.trimmingCharacters(in: .whitespacesAndNewlines),
            "--version", input.version.trimmingCharacters(in: .whitespacesAndNewlines)
        ]
        pushOpt(&args, "--notes", input.notes)
        args.append(contentsOf: ["--base-url", input.baseUrl.trimmingCharacters(in: .whitespacesAndNewlines)])
        args.append(contentsOf: ["--platform", input.platform.trimmingCharacters(in: .whitespacesAndNewlines)])
        args.append(contentsOf: ["--arch", input.arch.trimmingCharacters(in: .whitespacesAndNewlines)])
        args.append(contentsOf: ["--package-dir", input.packageDir])
        pushOpt(&args, "--artifact", input.artifact)
        pushOpt(&args, "--artifact-signature", input.artifactSignature)
        pushOpt(&args, "--output", input.output)
        pushOpt(&args, "--credential", input.credential)
        pushOpt(&args, "--pub-date", input.pubDate)
        return args
    }

    struct UpdateCheckInput: Equatable {
        var manifest = ""
        var signature = ""
        var trustRoot = ""
    }

    static func updateCheckArgs(_ input: UpdateCheckInput) -> [String] {
        var args = ["update", "check", "--manifest", input.manifest]
        pushOpt(&args, "--signature", input.signature)
        pushOpt(&args, "--trust-root", input.trustRoot)
        return args
    }

    // MARK: - Retry sign

    struct RetrySignRequest: Equatable {
        var config: String
        var target = ""
        var input: String?
        var out: String?
        var credential: String?
        var workspace = false
        var app: String?
    }

    static func retrySignArgs(_ request: RetrySignRequest) -> [String] {
        let target = request.target.trimmingCharacters(in: .whitespacesAndNewlines)
        var args = [
            "retry", "--from", "sign", "--config", request.config, "--target",
            target.isEmpty ? "android" : target
        ]
        if let app = request.app?.trimmingCharacters(in: .whitespacesAndNewlines), !app.isEmpty {
            args.append(contentsOf: ["--app", app])
        } else if request.workspace {
            args.append("--workspace")
        }
        pushOpt(&args, "--input", request.input)
        pushOpt(&args, "--out", request.out)
        pushOpt(&args, "--credential", request.credential)
        return args
    }

    // MARK: - History / deploy

    static func historyArgs(config: String, target: String?, limit: Int = 20) -> [String] {
        var args = ["history", "--config", config, "--limit", String(limit)]
        if let target = target?.trimmingCharacters(in: .whitespacesAndNewlines), !target.isEmpty {
            args.append(contentsOf: ["--target", target])
        }
        return args
    }

    static func deployLineLiffArgs(dir: String, config: String) -> [String] {
        ["deploy", "line-liff", "--dir", dir, "--config", config]
    }
}
