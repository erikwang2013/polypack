import Foundation

/// Built-in profile catalogue, config `trust_root` references and keychain
/// status evaluation for the Signing & Credentials page.

enum CredentialCatalog {
    static let builtinSigningProfiles: [String] = [
        "android-keystore", "apple-codesign", "harmonyos-hap-sign", "windows-authenticode",
        "linux-repo-gpg", "tizen-author", "freebsd-repo-pkg", "openbsd-signify", "netbsd-repo-gpg"
    ]
    static let pluginTrustProfile = "plugin-trust-root"
    static let publishProfiles: [(profile: String, env: String)] = [
        ("publish-wechat", "POLYPACK_WECHAT_CRED"),
        ("publish-alipay", "POLYPACK_ALIPAY_CRED"),
        ("publish-douyin", "POLYPACK_DOUYIN_CRED")
    ]

    /// Target → signing profile (`nil` = unsigned). Mirrors the CLI builtin map.
    static let targetSigning: [(target: String, profile: String?)] = [
        ("android", "android-keystore"), ("android-tv", "android-keystore"), ("fire-tv", "android-keystore"),
        ("grapheneos", "android-keystore"), ("android-automotive", "android-keystore"), ("wearos", "android-keystore"),
        ("ios", "apple-codesign"), ("tvos", "apple-codesign"), ("watchos", "apple-codesign"),
        ("harmonyos", "harmonyos-hap-sign"), ("harmonyos-tv", "harmonyos-hap-sign"),
        ("windows", "windows-authenticode"), ("macos", "apple-codesign"),
        ("linux", "linux-repo-gpg"), ("ubuntu", "linux-repo-gpg"), ("fedora", "linux-repo-gpg"), ("mint", "linux-repo-gpg"),
        ("chromeos", nil), ("chromeos-pwa", nil), ("web", nil), ("wechat", nil), ("alipay", nil), ("douyin", nil),
        ("quickapp", nil), ("tiktok-minis", nil), ("facebook-instant-games", nil), ("webos-tv", nil), ("vidaa-tv", nil),
        ("smartcast-tv", nil), ("roku", nil), ("kaios", nil), ("vxworks", nil), ("zephyr", nil), ("freertos", nil),
        ("qnx", nil), ("fitbit", nil), ("zepp", nil), ("autosar", nil), ("garmin", nil),
        ("tizen-tv", "tizen-author"), ("freebsd", "freebsd-repo-pkg"), ("openbsd", "openbsd-signify"), ("netbsd", "netbsd-repo-gpg")
    ]

    /// Apple notarization is guidance only — shown, never executed or stored.
    static let notaryCommand = "xcrun notarytool store-credentials \"apple-codesign\" --apple-id \"<APPLE_ID>\" --team-id \"<TEAM_ID>\" --password \"<APP_SPECIFIC_PASSWORD>\""

    static func profilesFor(target: String) -> [String] {
        targetSigning.compactMap { $0.target == target ? $0.profile : nil }
    }
}

enum RefSource: Equatable {
    case keyring
    case vault
    case env(String)

    func label(lang: String) -> String {
        let zh = lang == "zh"
        switch self {
        case .keyring: return zh ? "系统钥匙串" : "System keychain"
        case .vault: return "Vault"
        case .env(let variable): return zh ? "环境变量 \(variable)" : "Environment variable \(variable)"
        }
    }
}

struct ConfigRef: Equatable {
    let source: RefSource
}

struct ProfileRow: Equatable {
    let name: String
    let builtin: Bool
    let saved: Bool
    var buildTargets: [String]
    var configRefs: [ConfigRef]
    let publishEnv: String?
    let defaultKind: CredentialKind?

    /// Apple notarization uses notarytool's own keychain item, not our payload.
    var guidanceOnly: Bool { name == "apple-codesign" }
    var isPublish: Bool { publishEnv != nil }

    var keyringActions: Bool {
        !guidanceOnly && (builtin || saved || defaultKind != nil || !buildTargets.isEmpty || publishEnv != nil)
    }

    var affectedTargets: [String] { buildTargets }

    func buildRequiresKeychain(_ keyring: ProfileStatus) -> Bool {
        !buildTargets.isEmpty && keyring != .available
    }

    func referenceLabels(_ lang: String) -> [String] {
        configRefs.map { $0.source.label(lang: lang) }
    }
}

enum ProfileStatus: Equatable {
    case available
    case unconfigured
    case unreadable(String)

    var key: String {
        switch self {
        case .available: return "signing.status_available"
        case .unconfigured: return "signing.status_unconfigured"
        case .unreadable: return "signing.status_unreadable"
        }
    }

    func label(_ lang: String) -> String {
        let zh = lang == "zh"
        switch self {
        case .available: return zh ? "可用" : "Available"
        case .unconfigured: return zh ? "未配置" : "Not configured"
        case .unreadable: return zh ? "无法读取" : "Unreadable"
        }
    }

    var reason: String? {
        if case .unreadable(let reason) = self { return reason }
        return nil
    }
}

struct EnvState: Equatable {
    var envOverrides: [String: String]
    var vaultToken: Bool

    init(envOverrides: [String: String], vaultToken: Bool) {
        self.envOverrides = envOverrides.filter { Settings.isAllowedEnvKey($0.key) }
        self.vaultToken = vaultToken
    }

    static let vaultAddrKey = "VAULT_ADDR"
    static let vaultCacertKey = "VAULT_CACERT"

    func envValue(_ variable: String) -> String? {
        guard let raw = envOverrides[variable] else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    var vaultAddr: String? { envValue(EnvState.vaultAddrKey) }
    var vaultCacert: String? { envValue(EnvState.vaultCacertKey) }
    var vaultConfigured: Bool { vaultAddr != nil && vaultToken }
}

enum TestReadError: Error, Equatable {
    case notFound
    case keyring(String)
    case payload(PayloadError)

    func text(_ lang: String) -> String {
        let zh = lang == "zh"
        switch self {
        case .notFound: return zh ? "钥匙串中没有该档案的条目" : "No keychain entry for this profile"
        case .keyring(let reason): return zh ? "钥匙串读取失败：\(reason)" : "Keychain read failed: \(reason)"
        case .payload(let error): return error.text(lang: lang)
        }
    }
}

enum CredentialProfiles {
    static func mergeStatus(_ left: ProfileStatus, _ right: ProfileStatus) -> ProfileStatus {
        if case .unreadable(let reason) = left { return .unreadable(reason) }
        if case .unreadable(let reason) = right { return .unreadable(reason) }
        if left == .unconfigured || right == .unconfigured { return .unconfigured }
        return .available
    }

    /// Effective status: build signing reads keychain; publishing reads env injected
    /// by the keychain; trust_root refs evaluate per source; release/update use
    /// env/keychain/vault, defaulting to keychain.
    static func rowStatus(row: ProfileRow, keyring: ProfileStatus, env: EnvState) -> ProfileStatus {
        if row.guidanceOnly { return .unconfigured }
        var acc: ProfileStatus?
        let usesKeyring = row.configRefs.isEmpty || !row.buildTargets.isEmpty || row.publishEnv != nil
        if usesKeyring { acc = keyring }
        for item in row.configRefs {
            let status: ProfileStatus
            switch item.source {
            case .keyring:
                status = keyring
            case .vault:
                status = env.vaultConfigured ? .available : .unconfigured
            case .env(let variable):
                status = env.envValue(variable) != nil ? .available : .unconfigured
            }
            if let current = acc {
                acc = mergeStatus(current, status)
            } else {
                acc = status
            }
        }
        return acc ?? .unconfigured
    }

    private static func inlineValue(after key: String, in text: String) -> String? {
        var searchStart = text.startIndex
        while let range = text.range(of: key, range: searchStart..<text.endIndex) {
            let before = range.lowerBound == text.startIndex ? " " : text[text.index(before: range.lowerBound)]
            let after = range.upperBound == text.endIndex ? " " : text[range.upperBound]
            let boundaryBefore = before == " " || before == "\t" || before == "\u{7B}" || before == ","
            let boundaryAfter = after == " " || after == "\t" || after == "="
            if boundaryBefore && boundaryAfter {
                guard let eq = text[range.upperBound...].firstIndex(of: "=") else { return nil }
                var idx = text.index(after: eq)
                while idx < text.endIndex, text[idx] == " " || text[idx] == "\t" { idx = text.index(after: idx) }
                guard idx < text.endIndex else { return nil }
                if text[idx] == "\"" {
                    let start = text.index(after: idx)
                    guard let end = text[start...].firstIndex(of: "\"") else { return nil }
                    return String(text[start..<end])
                }
                if text[idx] == "{" { return nil }
                var end = idx
                while end < text.endIndex, ",}\n".contains(text[end]) == false, text[end] != " " {
                    end = text.index(after: end)
                }
                let token = String(text[idx..<end])
                return token.isEmpty ? nil : token
            }
            searchStart = range.upperBound
        }
        return nil
    }

    /// Resolve `trust_root = { name = "...", source = "keyring"|"vault"|{ env = { variable = "..." } } }`
    /// lines under `[[plugins]]`.
    static func parseTrustRootRefs(_ text: String) -> [(name: String, source: RefSource)] {
        var refs: [(name: String, source: RefSource)] = []
        for rawLine in text.split(whereSeparator: \.isNewline) {
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix("trust_root"), let brace = line.firstIndex(of: "{"), let close = line.lastIndex(of: "}"), close > brace else {
                continue
            }
            let afterKey = line.dropFirst("trust_root".count)
            guard let first = afterKey.first, first == " " || first == "\t" || first == "=" else { continue }
            let inline = String(line[brace...close])
            guard let rawName = inlineValue(after: "name", in: inline),
                  let name = try? CredentialPayload.normalizeProfileName(rawName)
            else { continue }
            let source: RefSource
            if let kind = inlineValue(after: "source", in: inline), kind == "keyring" {
                source = .keyring
            } else if let kind = inlineValue(after: "source", in: inline), kind == "vault" {
                source = .vault
            } else if let variable = inlineValue(after: "variable", in: inline), isValidEnvVariable(variable) {
                source = .env(variable)
            } else {
                continue
            }
            refs.append((name, source))
        }
        return refs
    }

    private static func isValidEnvVariable(_ variable: String) -> Bool {
        guard !variable.isEmpty, variable.count <= 128 else { return false }
        return variable.unicodeScalars.allSatisfy { scalar in
            scalar.value >= 48 && scalar.value <= 57
                || scalar.value >= 65 && scalar.value <= 90
                || scalar.value >= 97 && scalar.value <= 122
                || scalar == "_"
        }
    }

    private static func targetsFor(profile: String, declared: [String]?) -> [String] {
        CredentialCatalog.targetSigning.compactMap { entry in
            guard entry.profile == profile else { return nil }
            if let declared = declared, !declared.contains(entry.target) { return nil }
            return entry.target
        }
    }

    /// Merge builtin profiles, config trust_root refs, saved names and publish profiles.
    static func collectProfiles(declaredTargets: [String]?, configText: String?, saved: [String]) -> [ProfileRow] {
        let declared: [String]? = {
            guard let list = declaredTargets, !list.isEmpty else { return nil }
            return list
        }()
        var refs: [String: [ConfigRef]] = [:]
        if let text = configText {
            for item in parseTrustRootRefs(text) {
                refs[item.name, default: []].append(ConfigRef(source: item.source))
            }
        }
        let validSaved = saved.compactMap { try? CredentialPayload.normalizeProfileName($0) }
        var rows: [ProfileRow] = []
        var seen = Set<String>()

        func push(_ name: String, builtin: Bool) {
            guard seen.insert(name).inserted else { return }
            rows.append(ProfileRow(
                name: name,
                builtin: builtin,
                saved: validSaved.contains(name),
                buildTargets: builtin ? targetsFor(profile: name, declared: declared) : [],
                configRefs: refs.removeValue(forKey: name) ?? [],
                publishEnv: CredentialCatalog.publishProfiles.first { $0.profile == name }?.env,
                defaultKind: CredentialPayload.kindForProfile(name)
            ))
        }

        for profile in CredentialCatalog.builtinSigningProfiles { push(profile, builtin: true) }
        push(CredentialCatalog.pluginTrustProfile, builtin: true)
        for entry in CredentialCatalog.publishProfiles { push(entry.profile, builtin: true) }
        for name in validSaved { push(name, builtin: false) }
        for name in refs.keys.sorted() { push(name, builtin: false) }
        return rows
    }

    static func testRead(backend: KeychainBackend, profile: String) -> Result<CredentialKind, TestReadError> {
        let payload: String
        do {
            payload = try backend.get(account: profile)
        } catch KeychainError.notFound {
            return .failure(.notFound)
        } catch let error as KeychainError {
            switch error {
            case .notFound: return .failure(.notFound)
            case .unavailable(let reason), .other(let reason): return .failure(.keyring(reason))
            }
        } catch {
            return .failure(.keyring(String(describing: error)))
        }
        do {
            return .success(try CredentialPayload.testReadPayload(profile: profile, payload: payload))
        } catch let error as PayloadError {
            return .failure(.payload(error))
        } catch {
            return .failure(.payload(.invalidJson))
        }
    }

    static func testReadOkText(_ lang: String) -> String {
        lang == "zh" ? "可用于签名" : "Usable for signing"
    }

    static func inspectKeyring(backend: KeychainBackend, profile: String, lang: String) -> ProfileStatus {
        if case .unavailable(let reason) = backend.probe() { return .unreadable(reason) }
        do {
            let payload = try backend.get(account: profile)
            do {
                _ = try CredentialPayload.testReadPayload(profile: profile, payload: payload)
                return .available
            } catch let error as PayloadError {
                return .unreadable(error.text(lang: lang))
            }
        } catch KeychainError.notFound {
            return .unconfigured
        } catch let error as KeychainError {
            switch error {
            case .notFound: return .unconfigured
            case .unavailable(let reason), .other(let reason): return .unreadable(reason)
            }
        } catch {
            return .unreadable(String(describing: error))
        }
    }
}
