import Foundation

enum BridgeArgs {
    static let languages = ["kotlin", "swift", "napi"]
    static let androidAbis = ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"]
    static let defaultAarAbis = ["arm64-v8a", "x86_64"]
    static let ohosAbis = ["arm64-v8a", "armeabi-v7a", "x86_64"]
    static let defaultOhosAbis = ["arm64-v8a"]
    static let defaultMinSdk = 24

    private static func resolveLang(_ raw: String) throws -> String {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard languages.contains(value) else {
            throw ServiceError(zh: "未知的绑定语言：\(value)（可选 kotlin / swift / napi）", en: "Unknown binding language: \(value) (choose kotlin / swift / napi)")
        }
        return value
    }

    private static func resolveAbi(_ raw: String, table: [(String, String)], choices: [String], labelZh: String, labelEn: String) throws -> String {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let hit = table.first(where: { $0.0 == value || $0.1 == value }) { return hit.0 }
        throw ServiceError(zh: "未知的 \(labelZh) ABI：\(value)（可选 \(choices.joined(separator: " / "))）", en: "Unknown \(labelEn) ABI: \(value) (choose \(choices.joined(separator: " / ")))")
    }

    private static func normalizeProfile(_ raw: String) throws -> String {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty { return "local" }
        guard value == "local" || value == "ci" else {
            throw ServiceError(zh: "profile 只能是 local 或 ci：\(value)", en: "Profile must be local or ci: \(value)")
        }
        return value
    }

    private static func dedupPush(_ out: inout [String], _ value: String) {
        if !out.contains(value) { out.append(value) }
    }

    static func generateArgs(config: String, langs: [String], dryRun: Bool, cache: Bool) throws -> [String] {
        let configPath = try LocalPath.required(config, zh: "工程配置路径", en: "Project config path")
        if langs.isEmpty {
            throw ServiceError(zh: "至少选择一种绑定语言（kotlin / swift / napi）", en: "Select at least one binding language (kotlin / swift / napi)")
        }
        var normalized: [String] = []
        for lang in langs { dedupPush(&normalized, try resolveLang(lang)) }
        var args = ["bridge", "generate", "--config", configPath]
        for lang in normalized { args.append(contentsOf: ["--lang", lang]) }
        if cache { args.append("--cache") }
        if dryRun { args.append("--dry-run") }
        return args
    }

    struct AarInput: Equatable {
        var config = ""
        var abis: [String] = []
        var minSdk = ""
        var out = ""
        var kotlin = false
        var profile = ""
        var noCache = false
    }

    static func aarArgs(_ input: AarInput) throws -> [String] {
        let configPath = try LocalPath.required(input.config, zh: "工程配置路径", en: "Project config path")
        let table = [
            ("arm64-v8a", "aarch64-linux-android"), ("armeabi-v7a", "armv7-linux-androideabi"),
            ("x86_64", "x86_64-linux-android"), ("x86", "i686-linux-android")
        ]
        let pool = input.abis.isEmpty ? defaultAarAbis : input.abis
        var abis: [String] = []
        for raw in pool {
            dedupPush(&abis, try resolveAbi(raw, table: table, choices: androidAbis, labelZh: "Android", labelEn: "Android"))
        }
        let sdkText = input.minSdk.trimmingCharacters(in: .whitespacesAndNewlines)
        let minSdk: Int
        if sdkText.isEmpty {
            minSdk = defaultMinSdk
        } else {
            guard let parsed = Int(sdkText), parsed >= 1 else {
                throw ServiceError(zh: "minSdk 必须为正整数（≥ 1）：\(sdkText)", en: "minSdk must be a positive integer (≥ 1): \(sdkText)")
            }
            minSdk = parsed
        }
        let out = try LocalPath.optional(input.out, zh: "输出路径", en: "Output path")
        let profile = try normalizeProfile(input.profile)
        var args = ["bridge", "aar", "--config", configPath]
        for abi in abis { args.append(contentsOf: ["--abi", abi]) }
        args.append(contentsOf: ["--min-sdk", String(minSdk)])
        if let out = out { args.append(contentsOf: ["--out", out]) }
        if input.kotlin { args.append("--kotlin") }
        args.append(contentsOf: ["--profile", profile])
        if input.noCache { args.append("--no-cache") }
        return args
    }

    static func ohosArgs(config: String, abis: [String]) throws -> [String] {
        let configPath = try LocalPath.required(config, zh: "工程配置路径", en: "Project config path")
        let table = [
            ("arm64-v8a", "aarch64-unknown-linux-ohos"), ("armeabi-v7a", "armv7-unknown-linux-ohos"),
            ("x86_64", "x86_64-unknown-linux-ohos")
        ]
        let pool = abis.isEmpty ? defaultOhosAbis : abis
        var normalized: [String] = []
        for raw in pool {
            dedupPush(&normalized, try resolveAbi(raw, table: table, choices: ohosAbis, labelZh: "HarmonyOS", labelEn: "HarmonyOS"))
        }
        var args = ["bridge", "ohos", "--config", configPath]
        for abi in normalized { args.append(contentsOf: ["--abi", abi]) }
        return args
    }

    struct WasmInput: Equatable {
        var config = ""
        var out = ""
        var profile = ""
        var noCache = false
    }

    static func wasmArgs(_ input: WasmInput) throws -> [String] {
        let configPath = try LocalPath.required(input.config, zh: "工程配置路径", en: "Project config path")
        let out = try LocalPath.optional(input.out, zh: "输出目录", en: "Output directory")
        let profile = try normalizeProfile(input.profile)
        var args = ["bridge", "wasm", "--config", configPath]
        if let out = out { args.append(contentsOf: ["--out", out]) }
        args.append(contentsOf: ["--profile", profile])
        if input.noCache { args.append("--no-cache") }
        return args
    }
}
