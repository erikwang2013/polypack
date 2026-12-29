import Foundation

/// How a known tool override value is validated / picked in the UI.
enum ValueKind: String {
    case dir, file, text, epoch
}

/// Metadata for a known non-secret tool environment key.
struct ToolEnvKey: Equatable {
    let key: String
    let kind: ValueKind
    let zh: String
    let en: String

    func label(lang: String) -> String {
        lang == "zh" ? zh : en
    }
}

/// Structured "tool path overrides" list (all non-secret, stored in settings.json).
enum ToolEnv {
    static let keys: [ToolEnvKey] = [
        ToolEnvKey(key: "ANDROID_HOME", kind: .dir, zh: "Android SDK 根目录（Android 构建）。", en: "Android SDK root (Android builds)."),
        ToolEnvKey(key: "ANDROID_SDK_ROOT", kind: .dir, zh: "Android SDK 根目录（旧式兼容变量）。", en: "Android SDK root (legacy alias)."),
        ToolEnvKey(key: "ANDROID_NDK_HOME", kind: .dir, zh: "Android NDK 根目录。", en: "Android NDK root."),
        ToolEnvKey(key: "HARMONYOS_TOOLS", kind: .dir, zh: "HarmonyOS command-line-tools 根目录。", en: "HarmonyOS command-line-tools root."),
        ToolEnvKey(key: "EMSDK", kind: .dir, zh: "Emscripten SDK 根目录（Web / WASM）。", en: "Emscripten SDK root (Web / WASM)."),
        ToolEnvKey(key: "QNX_SDP_ROOT", kind: .dir, zh: "QNX SDP 根目录。", en: "QNX SDP root."),
        ToolEnvKey(key: "QNX_HOST", kind: .dir, zh: "QNX host 工具目录（<root>/host/<os>/<arch>）。", en: "QNX host tools directory (<root>/host/<os>/<arch>)."),
        ToolEnvKey(key: "QNX_TARGET", kind: .dir, zh: "QNX target 目录（<root>/target/<ver>）。", en: "QNX target directory (<root>/target/<ver>)."),
        ToolEnvKey(key: "POLYPACK_APKSIGNER", kind: .file, zh: "apksigner 可执行文件路径。", en: "apksigner executable path."),
        ToolEnvKey(key: "POLYPACK_HAP_SIGN_TOOL", kind: .file, zh: "HarmonyOS HAP 签名工具路径。", en: "HarmonyOS HAP signing tool path."),
        ToolEnvKey(key: "POLYPACK_BUNDLETOOL", kind: .file, zh: "bundletool JAR / 可执行文件路径。", en: "bundletool jar/executable path."),
        ToolEnvKey(key: "POLYPACK_WGT_LINT", kind: .file, zh: "Tizen wgt-lint 可执行文件路径。", en: "Tizen wgt-lint executable path."),
        ToolEnvKey(key: "POLYPACK_ARES_PACKAGE", kind: .file, zh: "webOS ares-package 可执行文件路径。", en: "webOS ares-package executable path."),
        ToolEnvKey(key: "WR_CC", kind: .file, zh: "Wind River 编译器（wr-cc）路径。", en: "Wind River compiler (wr-cc) path."),
        ToolEnvKey(key: "ZEPHYR_BASE", kind: .dir, zh: "Zephyr 源码根目录（west 工程）。", en: "Zephyr source root (west workspace)."),
        ToolEnvKey(key: "ZEPHYR_SDK_INSTALL_DIR", kind: .dir, zh: "Zephyr SDK 安装目录。", en: "Zephyr SDK install directory."),
        ToolEnvKey(key: "POLYPACK_FREERTOS_KERNEL_DIR", kind: .dir, zh: "FreeRTOS 内核目录（离线校验）。", en: "FreeRTOS kernel directory (offline checks)."),
        ToolEnvKey(key: "CIQ_MONKEYC", kind: .file, zh: "Garmin Connect IQ monkeyc 编译器路径。", en: "Garmin Connect IQ monkeyc compiler path."),
        ToolEnvKey(key: "CIQ_DEVKEY", kind: .file, zh: "Garmin Connect IQ 开发者密钥文件路径。", en: "Garmin Connect IQ developer key file path."),
        ToolEnvKey(key: "SOURCE_DATE_EPOCH", kind: .epoch, zh: "可复现构建时间戳（Unix 秒；留空 = 不设）。", en: "Reproducible build timestamp (Unix seconds; empty = unset)."),
        ToolEnvKey(key: "POLYPACK_IOS_IDENTITY", kind: .text, zh: "iOS 签名身份名称。", en: "iOS signing identity name."),
        ToolEnvKey(key: "POLYPACK_IOS_TEAM_ID", kind: .text, zh: "Apple 开发者 Team ID。", en: "Apple developer team ID."),
        ToolEnvKey(key: "POLYPACK_IOS_EXPORT_METHOD", kind: .text, zh: "iOS 导出方式（如 app-store / ad-hoc）。", en: "iOS export method (e.g. app-store / ad-hoc)."),
        ToolEnvKey(key: "VAULT_ADDR", kind: .text, zh: "Vault 服务地址（URL，非机密）。", en: "Vault server address (non-secret)."),
        ToolEnvKey(key: "VAULT_CACERT", kind: .file, zh: "Vault 服务端 CA 证书路径。", en: "Vault CA certificate path."),
        ToolEnvKey(key: "POLYPACK_OPENBSD_SIGNIFY_KEY", kind: .file, zh: "OpenBSD signify 签名公钥路径。", en: "OpenBSD signify public key path.")
    ]

    static func meta(for key: String) -> ToolEnvKey? {
        keys.first { $0.key == key }
    }

    static func isKnownToolKey(_ key: String) -> Bool {
        meta(for: key) != nil
    }

    static func isToolPathKey(_ key: String) -> Bool {
        guard let meta = meta(for: key) else { return false }
        return meta.kind == .dir || meta.kind == .file
    }

    /// Expand a leading `~` or `~/` using `home`; other forms are untouched.
    static func expandTilde(_ value: String, home: String?) -> String {
        guard let rawHome = home?.trimmingCharacters(in: .whitespacesAndNewlines), !rawHome.isEmpty else {
            return value
        }
        var base = rawHome
        while base.count > 1 && base.hasSuffix("/") { base.removeLast() }
        if value == "~" { return base }
        if value.hasPrefix("~/") {
            let rest = String(value.dropFirst(2))
            return base == "/" ? "/\(rest)" : "\(base)/\(rest)"
        }
        return value
    }

    /// Validate a tool override value. Never echoes the value in errors.
    static func validate(key: String, value: String) -> EnvValueError? {
        if Settings.isSecretEnvKey(key) { return .secretKey }
        if !Settings.isValidEnvKey(key) { return .invalidKey }
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { return .empty }
        if trimmed.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) {
            return .invalidChars
        }
        switch meta(for: key)?.kind {
        case .dir?, .file?:
            if !(trimmed.hasPrefix("/") || trimmed.hasPrefix("~")) { return .notAbsolutePath }
        case .epoch?:
            if trimmed.isEmpty || !trimmed.unicodeScalars.allSatisfy({ $0.value >= 48 && $0.value <= 57 }) || UInt64(trimmed) == nil {
                return .invalidEpoch
            }
        case .text?, nil:
            break
        }
        return nil
    }

    /// Effective sidecar PATH directories: app extras first, then inherited baseline.
    static func effectivePathDirs(baseline: String, extra: [String]) -> [String] {
        var dirs: [String] = []
        for raw in extra {
            let dir = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if !dir.isEmpty { dirs.append(dir) }
        }
        for part in baseline.split(separator: ":", omittingEmptySubsequences: false) {
            let dir = part.trimmingCharacters(in: .whitespacesAndNewlines)
            if !dir.isEmpty { dirs.append(dir) }
        }
        return dirs
    }

    static func effectivePathString(baseline: String, extra: [String]) -> String {
        effectivePathDirs(baseline: baseline, extra: extra).joined(separator: ":")
    }

    /// Read-only PATH provenance lines tagged `[prepended]` / `[inherited]`.
    static func formatPathSources(baseline: String, extra: [String], lang: String) -> String {
        let zh = lang == "zh"
        var lines: [String] = []
        for raw in extra {
            let dir = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if dir.isEmpty { continue }
            lines.append(zh ? "[补全] \(dir)" : "[prepended] \(dir)")
        }
        let inherited = baseline.split(separator: ":").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        if inherited.isEmpty {
            lines.append(zh ? "[继承] （基线 PATH 为空）" : "[inherited] (baseline PATH is empty)")
        } else {
            for dir in inherited {
                lines.append(zh ? "[继承] \(dir)" : "[inherited] \(dir)")
            }
        }
        return lines.joined(separator: "\n")
    }
}

/// Errors from validating a structured tool override.
enum EnvValueError: Equatable {
    case secretKey, invalidKey, empty, invalidChars, notAbsolutePath, invalidEpoch

    func message(lang: String, key: String) -> String {
        if lang == "zh" {
            switch self {
            case .secretKey: return "\(key) 是机密类变量名，不会写入 settings.json；请使用凭据 / 钥匙串设置。"
            case .invalidKey: return "\(key) 不是合法的环境变量名（需 UPPER_SNAKE 形式）。"
            case .empty: return "\(key) 的覆盖值不能为空；要恢复继承请点「恢复默认」。"
            case .invalidChars: return "\(key) 的值不能包含换行或控制字符。"
            case .notAbsolutePath: return "\(key) 需要绝对路径（或以 ~ 开头的路径）。"
            case .invalidEpoch: return "SOURCE_DATE_EPOCH 需为非负整数（Unix 秒）。"
            }
        }
        switch self {
        case .secretKey: return "\(key) looks like a secret key and is never written to settings.json; use credentials/keychain instead."
        case .invalidKey: return "\(key) is not a valid environment key (UPPER_SNAKE)."
        case .empty: return "\(key) cannot be empty; use Reset to inherit instead."
        case .invalidChars: return "\(key) must not contain newlines or control characters."
        case .notAbsolutePath: return "\(key) must be an absolute path (or start with ~)."
        case .invalidEpoch: return "SOURCE_DATE_EPOCH must be a non-negative integer (Unix seconds)."
        }
    }
}
