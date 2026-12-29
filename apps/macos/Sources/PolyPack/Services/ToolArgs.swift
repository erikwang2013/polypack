import Foundation

/// Local-path validation shared by plugin / farm / bridge / toolbox forms.
/// Only local paths are accepted: URLs and scheme prefixes (`http:`, `file:`, …) are rejected.
enum LocalPath {
    static func required(_ input: String, zh: String, en: String) throws -> String {
        let value = input.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty {
            throw ServiceError(zh: "请填写\(zh)", en: "\(en) is required")
        }
        if value.contains("://") {
            throw ServiceError(
                zh: "\(zh)只接受本地路径，不接受 URL：\(value)（索引与制品需先下载到本地）",
                en: "\(en) accepts local paths only, not URLs: \(value)"
            )
        }
        if let colon = value.firstIndex(of: ":") {
            let prefix = String(value[..<colon])
            let schemeLike = !prefix.isEmpty && !prefix.contains("/")
                && prefix.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || "+-.".contains($0)) }
            if schemeLike {
                throw ServiceError(
                    zh: "\(zh)只接受本地路径，不接受协议前缀 \(prefix):（例如 http: / file:）",
                    en: "\(en) accepts local paths only, not the scheme prefix \(prefix):"
                )
            }
        }
        if value.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) {
            throw ServiceError(zh: "\(zh)含控制字符", en: "\(en) contains control characters")
        }
        return value
    }

    static func optional(_ input: String, zh: String, en: String) throws -> String? {
        if input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return nil }
        return try required(input, zh: zh, en: en)
    }
}

enum PluginArgs {
    static let defaultIndexProfile = "plugin-index"
    static let defaultRevocationsProfile = "plugin-revocations"
    static let defaultPublisherProfile = "plugin-publisher"

    struct IndexInput: Equatable {
        var index = ""
        var indexSignature = ""
        var revocations = ""
        var revocationsSignature = ""
        var trustRoot = ""
        var revocationsTrustRoot = ""
        var state = ""
    }

    static func isValidNewPluginId(_ raw: String) -> Bool {
        let id = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !id.isEmpty, id.count <= 64, !id.hasPrefix("-"), !id.hasSuffix("-"), !id.contains("--") else { return false }
        return id.unicodeScalars.allSatisfy { s in
            (s.value >= 97 && s.value <= 122) || (s.value >= 48 && s.value <= 57) || s.value == 45
        }
    }

    static func isValidIndexPluginId(_ raw: String) -> Bool {
        let id = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !id.isEmpty, id.count <= 128 else { return false }
        let segments = id.split(separator: ".", omittingEmptySubsequences: false).map(String.init)
        guard segments.count >= 2 else { return false }
        return segments.allSatisfy { seg in
            !seg.isEmpty && seg.count <= 63 && !seg.hasPrefix("-") && !seg.hasSuffix("-")
                && seg.unicodeScalars.allSatisfy { s in
                    (s.value >= 97 && s.value <= 122) || (s.value >= 48 && s.value <= 57) || s.value == 45
                }
        }
    }

    private static func isValidEnvName(_ name: String) -> Bool {
        !name.isEmpty && name.count <= 128 && name.unicodeScalars.allSatisfy { s in
            (s.value >= 48 && s.value <= 57) || (s.value >= 65 && s.value <= 90) || (s.value >= 97 && s.value <= 122) || s.value == 95
        }
    }

    private static func isValidProfileName(_ name: String) -> Bool {
        !name.isEmpty && name.count <= 128
            && name.unicodeScalars.allSatisfy { s in
                (s.value >= 48 && s.value <= 57) || (s.value >= 65 && s.value <= 90) || (s.value >= 97 && s.value <= 122)
                    || s == 45 || s == 95 || s == 46
            }
    }

    /// Normalizes `env:VAR` / `keyring[:name]` / `vault[:name]`; returns the canonical ref string.
    static func normalizeTrustRef(_ raw: String, defaultProfile: String, zh: String, en: String) throws -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            throw ServiceError(
                zh: "请填写\(zh)凭据引用：env:变量名 / keyring[:条目名] / vault[:条目名]",
                en: "\(en) credential reference is required: env:VAR / keyring[:name] / vault[:name]"
            )
        }
        let parts = trimmed.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false).map(String.init)
        let kind = parts[0].trimmingCharacters(in: .whitespaces)
        let arg = parts.count > 1 ? parts[1].trimmingCharacters(in: .whitespaces) : ""
        switch kind {
        case "env":
            guard !arg.isEmpty else {
                throw ServiceError(zh: "env: 引用需要变量名（例如 env:PLUGIN_TRUST_ROOT）", en: "env: reference needs a variable name (e.g. env:PLUGIN_TRUST_ROOT)")
            }
            guard isValidEnvName(arg) else {
                throw ServiceError(zh: "\(zh)环境变量名非法：\(arg)", en: "\(en) environment variable name is invalid: \(arg)")
            }
            return "env:\(arg)"
        case "keyring", "vault":
            let name = arg.isEmpty ? defaultProfile : arg
            guard isValidProfileName(name) else {
                throw ServiceError(zh: "\(zh)档案名非法：\(name)", en: "\(en) profile name is invalid: \(name)")
            }
            return "\(kind):\(name)"
        default:
            throw ServiceError(
                zh: "无法解析\(zh)引用：可写 env:变量名 / keyring[:条目名] / vault[:条目名]",
                en: "Cannot parse \(en) reference: use env:VAR / keyring[:name] / vault[:name]"
            )
        }
    }

    /// Validates and normalizes index inputs. Does not check file existence.
    static func validateIndexInput(_ input: IndexInput) throws -> IndexInput {
        var out = input
        out.index = try LocalPath.required(input.index, zh: "索引路径", en: "Index path")
        out.indexSignature = try LocalPath.optional(input.indexSignature, zh: "索引签名路径", en: "Index signature path") ?? ""
        out.revocations = try LocalPath.optional(input.revocations, zh: "吊销快照路径", en: "Revocations snapshot path") ?? ""
        out.revocationsSignature = try LocalPath.optional(input.revocationsSignature, zh: "吊销快照签名路径", en: "Revocations signature path") ?? ""
        out.trustRoot = try normalizeTrustRef(input.trustRoot, defaultProfile: defaultIndexProfile, zh: "索引信任根", en: "Index trust root")
        out.revocationsTrustRoot = try normalizeTrustRef(input.revocationsTrustRoot, defaultProfile: defaultRevocationsProfile, zh: "吊销信任根", en: "Revocations trust root")
        if out.trustRoot == out.revocationsTrustRoot {
            throw ServiceError(
                zh: "索引信任根与吊销信任根不能使用同一把密钥（需相互独立，否则验签报 E_PLUGIN_0011）",
                en: "Index trust root and revocations trust root must use different keys (otherwise verification fails with E_PLUGIN_0011)"
            )
        }
        out.state = try LocalPath.optional(input.state, zh: "状态目录", en: "State directory") ?? ""
        return out
    }

    private static func pushIndexFlags(_ args: inout [String], _ index: IndexInput) {
        args.append(contentsOf: ["--index", index.index])
        if !index.indexSignature.isEmpty { args.append(contentsOf: ["--index-signature", index.indexSignature]) }
        if !index.revocations.isEmpty { args.append(contentsOf: ["--revocations", index.revocations]) }
        if !index.revocationsSignature.isEmpty { args.append(contentsOf: ["--revocations-signature", index.revocationsSignature]) }
        args.append(contentsOf: ["--trust-root", index.trustRoot])
        args.append(contentsOf: ["--revocations-trust-root", index.revocationsTrustRoot])
        if !index.state.isEmpty { args.append(contentsOf: ["--state", index.state]) }
    }

    static func newArgs(id: String, dir: String?, force: Bool) throws -> [String] {
        let trimmed = id.trimmingCharacters(in: .whitespacesAndNewlines)
        guard isValidNewPluginId(trimmed) else {
            throw ServiceError(
                zh: "插件 id 非法：\(trimmed.debugDescription)（需 kebab-case：小写字母 / 数字 / 连字符，≤64，不能以 - 开头/结尾或含 --）",
                en: "Invalid plugin id \(trimmed.debugDescription): kebab-case lowercase letters/digits/hyphens, ≤64, no leading/trailing '-' or '--'"
            )
        }
        var args = ["plugin", "new", trimmed]
        if let dir = try LocalPath.optional(dir ?? "", zh: "生成目录", en: "Output directory") {
            args.append(contentsOf: ["--dir", dir])
        }
        if force { args.append("--force") }
        return args
    }

    static func checkArgs(dir: String) throws -> [String] {
        ["plugin", "check", try LocalPath.required(dir, zh: "插件工程目录", en: "Plugin project directory")]
    }

    static func digestArgs(wasm: String) throws -> [String] {
        ["plugin", "digest", try LocalPath.required(wasm, zh: "wasm 文件", en: "WASM file")]
    }

    /// Parses `id[@version]`; id uses the reverse-domain index rule.
    static func parseSpec(_ spec: String) throws -> (id: String, version: String?) {
        let trimmed = spec.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            throw ServiceError(zh: "请填写插件 id 或 id@version", en: "Enter a plugin id or id@version")
        }
        var id = trimmed
        var version: String?
        if let at = trimmed.lastIndex(of: "@") {
            id = String(trimmed[..<at])
            let v = String(trimmed[trimmed.index(after: at)...])
            guard !v.isEmpty, v.count <= 64, v.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || ".-+".contains($0)) }) else {
                throw ServiceError(zh: "插件版本格式非法：\(v.debugDescription)", en: "Invalid plugin version: \(v.debugDescription)")
            }
            version = v
        }
        guard isValidIndexPluginId(id) else {
            throw ServiceError(
                zh: "插件 id 非法：\(id.debugDescription)（需反向域名式小写 id，如 dev.polypack.example）",
                en: "Invalid plugin id \(id.debugDescription): reverse-domain lowercase id required, e.g. dev.polypack.example"
            )
        }
        return (id.trimmingCharacters(in: .whitespacesAndNewlines), version)
    }

    static func addArgs(spec: String, index: IndexInput, publisherKey: String) throws -> [String] {
        let parsed = try parseSpec(spec)
        let normalizedIndex = try validateIndexInput(index)
        let publisher = try normalizeTrustRef(publisherKey, defaultProfile: defaultPublisherProfile, zh: "发布者公钥", en: "Publisher key")
        let specText = parsed.version.map { "\(parsed.id)@\($0)" } ?? parsed.id
        var args = ["plugin", "add", specText]
        pushIndexFlags(&args, normalizedIndex)
        args.append(contentsOf: ["--publisher-key", publisher])
        return args
    }

    static func searchArgs(query: String, index: IndexInput) throws -> [String] {
        let normalizedIndex = try validateIndexInput(index)
        var args = ["plugin", "search", query.trimmingCharacters(in: .whitespacesAndNewlines)]
        pushIndexFlags(&args, normalizedIndex)
        return args
    }
}

enum FarmArgs {
    static let defaultFarmDir = ".polypack-farm"
    static let defaultConfig = "polypack.toml"
    static let defaultIdleSecs = 60
    static let defaultWaitSecs = 120
    static let defaultRetries = 1

    struct WorkerInput: Equatable {
        var dir = ""
        var id = ""
        var targets: [String] = []
        var jobs = ""
        var idleSecs = ""
        var cache = ""
        var workDir = ""
        /// `<profile>=env:<VAR>` items.
        var credentials: [String] = []
    }

    struct SubmitInput: Equatable {
        var config = ""
        var dir = ""
        var targets: [String] = []
        var profile = ""
        var waitSecs = ""
        var retries = ""
        var projectDir = ""
        var cache = ""
    }

    private static func parseNonNegative(_ raw: String, fallback: Int, zh: String, en: String) throws -> Int {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty { return fallback }
        guard value.allSatisfy({ $0.isASCII && $0.isNumber }), let parsed = Int(value) else {
            throw ServiceError(zh: "\(zh)需为非负整数：\(value)", en: "\(en) must be a non-negative integer: \(value)")
        }
        return parsed
    }

    private static func profile(_ raw: String) throws -> String {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty { return "local" }
        guard value == "local" || value == "ci" else {
            throw ServiceError(zh: "profile 只能是 local 或 ci：\(value)", en: "Profile must be local or ci: \(value)")
        }
        return value
    }

    private static func targets(_ raw: [String]) throws -> [String] {
        var out: [String] = []
        for item in raw {
            let value = item.trimmingCharacters(in: .whitespacesAndNewlines)
            if value.isEmpty { continue }
            guard value.count <= 64, !value.hasPrefix("-"),
                  value.unicodeScalars.allSatisfy({ s in
                      (s.value >= 97 && s.value <= 122) || (s.value >= 48 && s.value <= 57)
                          || s.value == 45 || s.value == 95 || s.value == 46
                  })
            else {
                throw ServiceError(zh: "目标 id 非法：\(value)", en: "Invalid target id: \(value)")
            }
            if !out.contains(value) { out.append(value) }
        }
        return out
    }

    private static func cache(_ raw: String) throws -> String {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty { return "local" }
        if value.hasPrefix("s3://") {
            let rest = String(value.dropFirst("s3://".count))
            guard !rest.contains("?"), !rest.contains("#") else {
                throw ServiceError(zh: "s3:// 缓存地址不接受 query / fragment", en: "s3:// cache URL must not contain a query or fragment")
            }
            let bucket = rest.split(separator: "/").first.map(String.init) ?? ""
            guard !bucket.isEmpty else {
                throw ServiceError(zh: "s3:// 缓存地址缺少桶名（写成 s3://<bucket>[/<prefix>]）", en: "s3:// cache URL is missing a bucket (use s3://<bucket>[/<prefix>])")
            }
            guard !bucket.contains("@"), !bucket.unicodeScalars.contains(where: { CharacterSet.whitespacesAndNewlines.contains($0) || CharacterSet.controlCharacters.contains($0) }) else {
                throw ServiceError(zh: "s3:// 桶名含非法字符（空白 / 控制符 / @）", en: "s3:// bucket name contains disallowed characters (whitespace / control / @)")
            }
            return value
        }
        if value.contains("://") {
            throw ServiceError(zh: "缓存后端只接受 local、本地共享目录或 s3://<bucket>[/<prefix>]", en: "Cache backend accepts only local, a shared directory, or s3://<bucket>[/<prefix>]")
        }
        return try LocalPath.required(value, zh: "缓存目录", en: "Cache directory")
    }

    private static func credentialMapping(_ raw: String) throws -> String {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty {
            throw ServiceError(zh: "请填写凭据映射：<档案名>=env:<变量名>（只填名字，不填值）", en: "Enter a credential mapping <profile>=env:<VAR> (names only, never values)")
        }
        guard let eq = value.firstIndex(of: "=") else {
            throw ServiceError(zh: "凭据映射缺少 =：写成 <档案名>=env:<变量名>（只填名字，不填值）", en: "Credential mapping is missing =: use <profile>=env:<VAR> (names only)")
        }
        let profile = String(value[..<eq]).trimmingCharacters(in: .whitespaces)
        let source = String(value[value.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
        if source.contains("=") {
            throw ServiceError(zh: "凭据映射格式非法：只接受 <档案名>=env:<变量名>，不要在界面填写明文值", en: "Invalid credential mapping: only <profile>=env:<VAR> is accepted; never enter plaintext values")
        }
        guard source.hasPrefix("env:") else {
            throw ServiceError(zh: "凭据映射只接受 env:<变量名> 来源；明文值绝不填进界面", en: "Credential mapping only accepts env:<VAR>; never enter plaintext values")
        }
        let variable = String(source.dropFirst("env:".count)).trimmingCharacters(in: .whitespaces)
        let profileOK = !profile.isEmpty && profile.count <= 128 && profile.unicodeScalars.allSatisfy { s in
            (s.value >= 48 && s.value <= 57) || (s.value >= 65 && s.value <= 90) || (s.value >= 97 && s.value <= 122)
                || s == 45 || s == 95 || s == 46
        }
        guard profileOK else {
            throw ServiceError(zh: "凭据档案名非法：\(profile)（这里只填档案名，不填值）", en: "Invalid credential profile name: \(profile) (profile name only, not a value)")
        }
        let envOK = !variable.isEmpty && variable.count <= 128 && variable.unicodeScalars.allSatisfy { s in
            (s.value >= 48 && s.value <= 57) || (s.value >= 65 && s.value <= 90) || (s.value >= 97 && s.value <= 122) || s.value == 95
        }
        guard envOK else {
            throw ServiceError(zh: "环境变量名非法：\(variable)（这里只填变量名，不填值）", en: "Invalid environment variable name: \(variable) (variable name only, not a value)")
        }
        return "\(profile)=env:\(variable)"
    }

    static func workerArgs(_ input: WorkerInput) throws -> [String] {
        let dir = try LocalPath.optional(input.dir, zh: "农场目录", en: "Farm directory") ?? defaultFarmDir
        let id = input.id.trimmingCharacters(in: .whitespacesAndNewlines)
        if !id.isEmpty {
            let ok = id.count <= 64 && !id.hasPrefix("-") && id.unicodeScalars.allSatisfy { s in
                (s.value >= 48 && s.value <= 57) || (s.value >= 65 && s.value <= 90) || (s.value >= 97 && s.value <= 122)
                    || s == 45 || s == 95 || s == 46
            }
            guard ok else {
                throw ServiceError(zh: "worker id 非法：\(id)（字母数字与 - _ .，≤64）", en: "Invalid worker id: \(id) (letters, digits and - _ ., ≤64)")
            }
        }
        let targetList = try targets(input.targets)
        let jobs = try parseNonNegative(input.jobs, fallback: 0, zh: "最多任务数", en: "Max jobs")
        let idle = try parseNonNegative(input.idleSecs, fallback: defaultIdleSecs, zh: "空闲秒数", en: "Idle seconds")
        let cacheValue = try cache(input.cache)
        let workDir = try LocalPath.optional(input.workDir, zh: "工作目录父路径", en: "Work directory parent")
        var credentials: [String] = []
        for raw in input.credentials {
            let mapping = try credentialMapping(raw)
            if !credentials.contains(mapping) { credentials.append(mapping) }
        }
        var args = ["farm", "worker", "--dir", dir]
        if !id.isEmpty { args.append(contentsOf: ["--id", id]) }
        for target in targetList { args.append(contentsOf: ["--target", target]) }
        args.append(contentsOf: ["--jobs", String(jobs), "--idle", String(idle), "--cache", cacheValue])
        if let workDir = workDir { args.append(contentsOf: ["--work-dir", workDir]) }
        for credential in credentials { args.append(contentsOf: ["--credential", credential]) }
        return args
    }

    static func submitArgs(_ input: SubmitInput) throws -> [String] {
        let config = try LocalPath.optional(input.config, zh: "构建地配置路径", en: "Build-site config path") ?? defaultConfig
        let dir = try LocalPath.optional(input.dir, zh: "农场目录", en: "Farm directory") ?? defaultFarmDir
        let targetList = try targets(input.targets)
        let profileValue = try profile(input.profile)
        let wait = try parseNonNegative(input.waitSecs, fallback: defaultWaitSecs, zh: "等待上限秒数", en: "Wait limit seconds")
        let retries = try parseNonNegative(input.retries, fallback: defaultRetries, zh: "重试次数", en: "Retries")
        let projectDir = try LocalPath.optional(input.projectDir, zh: "构建地工程路径", en: "Build-site project path")
        let cacheValue = try cache(input.cache)
        var args = ["farm", "submit", "--config", config, "--dir", dir]
        for target in targetList { args.append(contentsOf: ["--target", target]) }
        args.append(contentsOf: ["--profile", profileValue, "--wait", String(wait), "--retries", String(retries)])
        if let projectDir = projectDir { args.append(contentsOf: ["--project-dir", projectDir]) }
        args.append(contentsOf: ["--cache", cacheValue])
        return args
    }
}
