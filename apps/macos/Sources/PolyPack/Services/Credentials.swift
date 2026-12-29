import Foundation

/// Credential payload contract, mirroring the CLI's `base64(JSON)` format.
/// Errors carry field names and reasons only — never field values.

enum CredentialKind: String, CaseIterable, Equatable {
    case androidKeystore = "android-keystore"
    case harmonyOs = "harmonyos"
    case gpgSigning = "gpg-signing"
    case trustRoot = "trust-root"
    case wechat = "wechat"
    case alipay = "alipay"
    case douyin = "douyin"

    var id: String { rawValue }

    var zh: String {
        switch self {
        case .androidKeystore: return "Android / 通用签名密钥库"
        case .harmonyOs: return "HarmonyOS HAP 签名"
        case .gpgSigning: return "GPG 仓库 / 插件签名密钥"
        case .trustRoot: return "插件信任根公钥"
        case .wechat: return "微信小程序发布凭据"
        case .alipay: return "支付宝小程序发布凭据"
        case .douyin: return "抖音小程序发布凭据"
        }
    }

    var en: String {
        switch self {
        case .androidKeystore: return "Android / generic signing keystore"
        case .harmonyOs: return "HarmonyOS HAP signing"
        case .gpgSigning: return "GPG repo / plugin signing key"
        case .trustRoot: return "Plugin trust root public key"
        case .wechat: return "WeChat mini program publish"
        case .alipay: return "Alipay mini program publish"
        case .douyin: return "Douyin mini program publish"
        }
    }

    func label(_ lang: String) -> String { lang == "zh" ? zh : en }

    var defaultProfile: String {
        switch self {
        case .androidKeystore: return "android-keystore"
        case .harmonyOs: return "harmonyos-hap-sign"
        case .gpgSigning: return "linux-repo-gpg"
        case .trustRoot: return "plugin-trust-root"
        case .wechat: return "publish-wechat"
        case .alipay: return "publish-alipay"
        case .douyin: return "publish-douyin"
        }
    }

    var fields: [FieldSpec] { CredentialFields.fields(self) }
}

enum FieldSource: Equatable {
    case text, secret, fileBase64, fileText
}

struct FieldSpec: Equatable {
    let key: String
    let zh: String
    let en: String
    let source: FieldSource
    let required: Bool

    func label(_ lang: String) -> String { lang == "zh" ? zh : en }
}

enum CredentialFields {
    static func fields(_ kind: CredentialKind) -> [FieldSpec] {
        switch kind {
        case .androidKeystore: return android
        case .harmonyOs: return harmony
        case .gpgSigning: return gpg
        case .trustRoot: return trust
        case .wechat: return wechat
        case .alipay: return alipay
        case .douyin: return douyin
        }
    }

    private static let keystoreFile = FieldSpec(key: "keystore", zh: "密钥库文件（PKCS12 / JKS）", en: "Keystore file (PKCS12 / JKS)", source: .fileBase64, required: true)
    private static let storePassword = FieldSpec(key: "store_password", zh: "密钥库口令", en: "Keystore password", source: .secret, required: true)
    private static let keyAlias = FieldSpec(key: "key_alias", zh: "密钥别名（可留空）", en: "Key alias (optional)", source: .text, required: false)
    private static let keyPassword = FieldSpec(key: "key_password", zh: "密钥口令（可留空，回退密钥库口令）", en: "Key password (optional, defaults to store password)", source: .secret, required: false)

    static let android: [FieldSpec] = [keystoreFile, storePassword, keyAlias, keyPassword]

    static let harmony: [FieldSpec] = [
        keystoreFile,
        storePassword,
        FieldSpec(key: "app_cert", zh: "应用证书链文件（PEM）", en: "App certificate chain file (PEM)", source: .fileBase64, required: true),
        FieldSpec(key: "profile", zh: "已签名 Profile 文件（p7b）", en: "Signed profile file (p7b)", source: .fileBase64, required: true),
        keyAlias,
        keyPassword
    ]

    static let gpg: [FieldSpec] = [
        FieldSpec(key: "keystore", zh: "私钥导出文件（gpg --export-secret-keys）", en: "Exported secret key file (gpg --export-secret-keys)", source: .fileBase64, required: true),
        FieldSpec(key: "store_password", zh: "私钥口令", en: "Key passphrase", source: .secret, required: true),
        FieldSpec(key: "key_alias", zh: "指纹 / UID（可留空）", en: "Fingerprint / UID (optional)", source: .text, required: false)
    ]

    static let trust: [FieldSpec] = [
        FieldSpec(key: "public_key", zh: "信任根公钥文件（ASCII-armor 或二进制）", en: "Trust root public key file (ASCII-armor or binary)", source: .fileBase64, required: true)
    ]

    static let wechat: [FieldSpec] = [
        FieldSpec(key: "appid", zh: "AppID", en: "AppID", source: .text, required: true),
        FieldSpec(key: "secret", zh: "AppSecret", en: "AppSecret", source: .secret, required: true),
        FieldSpec(key: "private_key", zh: "代码上传私钥文件（PEM）", en: "Code upload private key file (PEM)", source: .fileText, required: true)
    ]

    static let alipay: [FieldSpec] = [
        FieldSpec(key: "app_id", zh: "AppID", en: "AppID", source: .text, required: true),
        FieldSpec(key: "private_key", zh: "应用私钥文件（PEM RSA2）", en: "App private key file (PEM RSA2)", source: .fileText, required: true),
        FieldSpec(key: "app_auth_token", zh: "AppAuthToken（可留空）", en: "AppAuthToken (optional)", source: .secret, required: false)
    ]

    static let douyin: [FieldSpec] = [
        FieldSpec(key: "access_token", zh: "AccessToken", en: "AccessToken", source: .secret, required: true)
    ]
}

enum FieldValue: Equatable {
    case text(String)
    case fileBytes(Data)
    case fileText(String)

    var isBlank: Bool {
        switch self {
        case .text(let value), .fileText(let value):
            return value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        case .fileBytes(let data):
            return data.isEmpty
        }
    }

    /// JSON string representation: files are base64, text stays literal.
    var jsonString: String {
        switch self {
        case .text(let value), .fileText(let value): return value
        case .fileBytes(let data): return data.base64EncodedString()
        }
    }

    /// Redacted description, safe for logs.
    var redactedDescription: String {
        switch self {
        case .text: return "text(<redacted>)"
        case .fileText: return "fileText(<redacted>)"
        case .fileBytes: return "fileBytes(<redacted>)"
        }
    }
}

enum PayloadError: Error, Equatable {
    case missing(String)
    case empty(String)
    case invalidBase64(String)
    case invalidType(String)
    case invalidJson
    case invalidProfile
    case unknownKind

    func text(lang: String) -> String {
        let zh = lang == "zh"
        switch self {
        case .missing(let field): return zh ? "缺少必填字段：\(field)" : "Missing required field: \(field)"
        case .empty(let field): return zh ? "字段 \(field) 为空" : "Field \(field) is empty"
        case .invalidBase64(let field): return zh ? "字段 \(field) 不是合法 base64" : "Field \(field) is not valid base64"
        case .invalidType(let field): return zh ? "字段 \(field) 类型错误（应为字符串）" : "Field \(field) has wrong type (expected string)"
        case .invalidJson: return zh ? "载荷不是合法 base64(JSON)" : "Payload is not valid base64(JSON)"
        case .invalidProfile: return zh ? "档案名不合法：1–64 位 ASCII 字母、数字、-、_、.，且不能使用保留名" : "Invalid profile name: 1-64 ASCII letters, digits, -, _, . (reserved names rejected)"
        case .unknownKind: return zh ? "无法识别的凭据载荷" : "Unrecognized credential payload"
        }
    }
}

enum CredentialPayload {
    static let probeAccount = "polypack-probe"
    static let vaultTokenAccount = "vault-token"

    /// Trim, enforce 1–64 chars of ASCII alnum / `-_.`, reject reserved accounts.
    static func normalizeProfileName(_ raw: String) throws -> String {
        let name = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let validLength = !name.isEmpty && name.count <= 64
        let validChars = name.unicodeScalars.allSatisfy { scalar in
            scalar.value >= 48 && scalar.value <= 57
                || scalar.value >= 65 && scalar.value <= 90
                || scalar.value >= 97 && scalar.value <= 122
                || scalar == "-" || scalar == "_" || scalar == "."
        }
        guard validLength, validChars, name != vaultTokenAccount, name != probeAccount else {
            throw PayloadError.invalidProfile
        }
        return name
    }

    static func kindForProfile(_ profile: String) -> CredentialKind? {
        switch profile {
        case "publish-wechat": return .wechat
        case "publish-alipay": return .alipay
        case "publish-douyin": return .douyin
        case "plugin-trust-root": return .trustRoot
        case "harmonyos-hap-sign": return .harmonyOs
        case "linux-repo-gpg", "netbsd-repo-gpg": return .gpgSigning
        case "android-keystore", "windows-authenticode", "tizen-author", "freebsd-repo-pkg", "openbsd-signify":
            return .androidKeystore
        default:
            let lower = profile.lowercased()
            if lower.contains("trust") { return .trustRoot }
            if lower.contains("harmony") { return .harmonyOs }
            if lower.contains("gpg") { return .gpgSigning }
            if lower.contains("wechat") { return .wechat }
            if lower.contains("alipay") { return .alipay }
            if lower.contains("douyin") { return .douyin }
            return nil
        }
    }

    static func kindFromMap(profile: String, map: [String: JSONValue]) throws -> CredentialKind {
        if map["public_key"] != nil { return .trustRoot }
        if map["keystore"] != nil {
            if map["app_cert"] != nil || map["profile"] != nil { return .harmonyOs }
            if profile.lowercased().contains("gpg") { return .gpgSigning }
            return .androidKeystore
        }
        if map["appid"] != nil { return .wechat }
        if map["app_id"] != nil { return .alipay }
        if map["access_token"] != nil { return .douyin }
        throw PayloadError.unknownKind
    }

    static func decodePayload(_ payload: String) throws -> [String: JSONValue] {
        let trimmed = payload.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let data = Data(base64Encoded: trimmed),
              let any = try? JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed]),
              let object = any as? [String: Any]
        else { throw PayloadError.invalidJson }
        var map: [String: JSONValue] = [:]
        for (key, value) in object {
            map[key] = JSONValue(any: value)
        }
        return map
    }

    static func encodeMap(_ map: [String: JSONValue]) throws -> String {
        let json = JSONValue.object(map).encoded(pretty: false)
        return Data(json.utf8).base64EncodedString()
    }

    private static func requireStr(_ map: [String: JSONValue], _ field: String, trimEmpty: Bool) throws -> String {
        guard let value = map[field] else { throw PayloadError.missing(field) }
        guard case .string(let text) = value else { throw PayloadError.invalidType(field) }
        let isEmpty = trimEmpty ? text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty : text.isEmpty
        if isEmpty { throw PayloadError.empty(field) }
        return text
    }

    private static func requireBytes(_ map: [String: JSONValue], _ field: String) throws -> Data {
        let text = try requireStr(map, field, trimEmpty: false)
        guard let data = Data(base64Encoded: text) else { throw PayloadError.invalidBase64(field) }
        if data.isEmpty { throw PayloadError.empty(field) }
        return data
    }

    private static func checkOptionalString(_ map: [String: JSONValue], _ field: String, base64: Bool) throws {
        guard let value = map[field] else { return }
        guard case .string(let text) = value else { throw PayloadError.invalidType(field) }
        if base64 {
            guard let data = Data(base64Encoded: text) else { throw PayloadError.invalidBase64(field) }
            if data.isEmpty { throw PayloadError.empty(field) }
        }
    }

    private static func validateSigning(_ map: [String: JSONValue], requireHarmony: Bool) throws {
        _ = try requireBytes(map, "keystore")
        _ = try requireStr(map, "store_password", trimEmpty: false)
        try checkOptionalString(map, "key_alias", base64: false)
        try checkOptionalString(map, "key_password", base64: false)
        try checkOptionalString(map, "app_cert", base64: true)
        try checkOptionalString(map, "profile", base64: true)
        if requireHarmony {
            _ = try requireBytes(map, "app_cert")
            _ = try requireBytes(map, "profile")
        }
    }

    static func validateMap(kind: CredentialKind, map: [String: JSONValue]) throws {
        switch kind {
        case .androidKeystore, .gpgSigning:
            try validateSigning(map, requireHarmony: false)
        case .harmonyOs:
            try validateSigning(map, requireHarmony: true)
        case .trustRoot:
            _ = try requireBytes(map, "public_key")
        case .wechat:
            _ = try requireStr(map, "appid", trimEmpty: true)
            _ = try requireStr(map, "secret", trimEmpty: true)
            _ = try requireStr(map, "private_key", trimEmpty: true)
        case .alipay:
            _ = try requireStr(map, "app_id", trimEmpty: true)
            _ = try requireStr(map, "private_key", trimEmpty: true)
            try checkOptionalString(map, "app_auth_token", base64: false)
        case .douyin:
            _ = try requireStr(map, "access_token", trimEmpty: true)
        }
    }

    static func buildPayload(kind: CredentialKind, values: [String: FieldValue]) throws -> String {
        var map: [String: JSONValue] = [:]
        for spec in kind.fields {
            guard let value = values[spec.key] else {
                if spec.required { throw PayloadError.missing(spec.key) }
                continue
            }
            if value.isBlank {
                if spec.required { throw PayloadError.empty(spec.key) }
                continue
            }
            map[spec.key] = .string(value.jsonString)
        }
        try validateMap(kind: kind, map: map)
        return try encodeMap(map)
    }

    /// Kind for profile + payload (known profile first, otherwise inferred from shape).
    static func payloadKind(profile: String, payload: String) throws -> CredentialKind {
        let map = try decodePayload(payload)
        if let kind = kindForProfile(profile) {
            try validateMap(kind: kind, map: map)
            return kind
        }
        let kind = try kindFromMap(profile: profile, map: map)
        try validateMap(kind: kind, map: map)
        return kind
    }

    static func testReadPayload(profile: String, payload: String) throws -> CredentialKind {
        try payloadKind(profile: profile, payload: payload)
    }

    /// Merge non-blank changes into an existing payload; blank fields keep their value.
    static func updatePayload(profile: String, existing: String, changes: [String: FieldValue]) throws -> String {
        var map = try decodePayload(existing)
        let kind: CredentialKind
        if let known = kindForProfile(profile) {
            kind = known
        } else {
            kind = try kindFromMap(profile: profile, map: map)
        }
        try validateMap(kind: kind, map: map)
        let allowed = Set(kind.fields.map { $0.key })
        for (key, value) in changes {
            if value.isBlank || !allowed.contains(key) { continue }
            map[key] = .string(value.jsonString)
        }
        try validateMap(kind: kind, map: map)
        return try encodeMap(map)
    }
}
