import Foundation

/// A recently opened project entry: either a folder containing `polypack.toml`
/// or an explicit config file of any name.
struct RecentProject: Codable, Equatable, Hashable {
    var path: String
    var config: Bool

    init(path: String, config: Bool = false) {
        self.path = path
        self.config = config
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        path = try container.decode(String.self, forKey: .path)
        config = (try? container.decodeIfPresent(Bool.self, forKey: .config)) ?? false
    }

    enum CodingKeys: String, CodingKey {
        case path, config
    }
}

/// Unfinished long task left over from a previous run (startup hint only).
struct LastTask: Codable, Equatable {
    var label: String
    var startedUnix: UInt64

    init(label: String, startedUnix: UInt64 = 0) {
        self.label = label
        self.startedUnix = startedUnix
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        label = (try? container.decode(String.self, forKey: .label)) ?? ""
        startedUnix = (try? container.decodeIfPresent(UInt64.self, forKey: .startedUnix)) ?? 0
    }

    enum CodingKeys: String, CodingKey {
        case label
        case startedUnix = "started_unix"
    }
}

/// Persisted non-secret app settings at
/// `~/Library/Application Support/com.polypack.app/settings.json`.
/// Stored in snake_case JSON, compatible with the Linux/Windows clients.
struct Settings: Codable, Equatable {
    static let recentLimit = 10
    static let credentialProfilesLimit = 64
    static let defaultWindowWidth = 1180
    static let defaultWindowHeight = 760
    static let minWindowWidth = 960
    static let minWindowHeight = 640
    static let maxWindowDim = 10_000

    /// Interface language mode: `system` / `zh` / `en`.
    var lang: String
    /// Appearance: `system` / `light` / `dark`.
    var theme: String
    /// Recent projects, newest first; tolerant of the legacy `[String]` shape.
    var recentProjects: [RecentProject]
    /// Directories prepended to the sidecar PATH.
    var extraPath: [String]
    /// Non-secret environment overrides applied to sidecar children only.
    var envOverrides: [String: String]
    var onboardingDone: Bool
    /// Profile names written to the system keychain by this app (never secrets).
    var credentialProfiles: [String]
    var mode: String
    var notifications: Bool
    var defaultProfile: String
    var startup: String
    var updateChannel: String
    var lastProject: RecentProject?
    var lastTask: LastTask?
    var windowWidth: Int
    var windowHeight: Int
    var windowMaximized: Bool

    init(
        lang: String = "system",
        theme: String = "system",
        recentProjects: [RecentProject] = [],
        extraPath: [String] = [],
        envOverrides: [String: String] = [:],
        onboardingDone: Bool = false,
        credentialProfiles: [String] = [],
        mode: String = "simple",
        notifications: Bool = true,
        defaultProfile: String = "local",
        startup: String = "home",
        updateChannel: String = "stable",
        lastProject: RecentProject? = nil,
        lastTask: LastTask? = nil,
        windowWidth: Int = Settings.defaultWindowWidth,
        windowHeight: Int = Settings.defaultWindowHeight,
        windowMaximized: Bool = false
    ) {
        self.lang = lang
        self.theme = theme
        self.recentProjects = recentProjects
        self.extraPath = extraPath
        self.envOverrides = envOverrides
        self.onboardingDone = onboardingDone
        self.credentialProfiles = credentialProfiles
        self.mode = mode
        self.notifications = notifications
        self.defaultProfile = defaultProfile
        self.startup = startup
        self.updateChannel = updateChannel
        self.lastProject = lastProject
        self.lastTask = lastTask
        self.windowWidth = windowWidth
        self.windowHeight = windowHeight
        self.windowMaximized = windowMaximized
    }

    enum CodingKeys: String, CodingKey {
        case lang, theme
        case recentProjects = "recent_projects"
        case extraPath = "extra_path"
        case envOverrides = "env_overrides"
        case onboardingDone = "onboarding_done"
        case credentialProfiles = "credential_profiles"
        case mode, notifications
        case defaultProfile = "default_profile"
        case startup
        case updateChannel = "update_channel"
        case lastProject = "last_project"
        case lastTask = "last_task"
        case windowWidth = "window_width"
        case windowHeight = "window_height"
        case windowMaximized = "window_maximized"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        lang = Settings.value(c, .lang) ?? "system"
        theme = Settings.value(c, .theme) ?? "system"
        if let list: [RecentProject] = Settings.value(c, .recentProjects) {
            recentProjects = list
        } else if let paths: [String] = Settings.value(c, .recentProjects) {
            recentProjects = paths.map { RecentProject(path: $0, config: false) }
        } else {
            recentProjects = []
        }
        extraPath = Settings.value(c, .extraPath) ?? []
        envOverrides = Settings.value(c, .envOverrides) ?? [:]
        onboardingDone = Settings.value(c, .onboardingDone) ?? false
        credentialProfiles = Settings.value(c, .credentialProfiles) ?? []
        mode = Settings.value(c, .mode) ?? "simple"
        notifications = Settings.value(c, .notifications) ?? true
        defaultProfile = Settings.value(c, .defaultProfile) ?? "local"
        startup = Settings.value(c, .startup) ?? "home"
        updateChannel = Settings.value(c, .updateChannel) ?? "stable"
        lastProject = Settings.value(c, .lastProject)
        lastTask = Settings.value(c, .lastTask)
        windowWidth = Settings.value(c, .windowWidth) ?? Settings.defaultWindowWidth
        windowHeight = Settings.value(c, .windowHeight) ?? Settings.defaultWindowHeight
        windowMaximized = Settings.value(c, .windowMaximized) ?? false
    }

    private static func value<T: Decodable>(_ c: KeyedDecodingContainer<CodingKeys>, _ key: CodingKeys) -> T? {
        guard let v = try? c.decodeIfPresent(T.self, forKey: key) else { return nil }
        return v
    }
}

// MARK: - Normalization

extension Settings {
    /// Validate enum fields, clamp window bounds, and drop secret or malformed
    /// environment overrides. Called on load and before every save.
    mutating func normalize() {
        if !["system", "zh", "en"].contains(lang) { lang = "system" }
        if !["system", "light", "dark"].contains(theme) { theme = "system" }
        if !["simple", "advanced"].contains(mode) { mode = "simple" }
        if !["local", "ci"].contains(defaultProfile) { defaultProfile = "local" }
        if !["home", "restore"].contains(startup) { startup = "home" }
        if !["stable", "beta"].contains(updateChannel) { updateChannel = "stable" }
        if let entry = lastProject {
            let trimmed = entry.path.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty {
                lastProject = nil
            } else {
                lastProject?.path = trimmed
            }
        }
        windowWidth = min(max(windowWidth, Settings.minWindowWidth), Settings.maxWindowDim)
        windowHeight = min(max(windowHeight, Settings.minWindowHeight), Settings.maxWindowDim)
        if let task = lastTask {
            let trimmed = task.label.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty {
                lastTask = nil
            } else {
                lastTask?.label = trimmed
            }
        }
        recentProjects.removeAll { $0.path.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        if recentProjects.count > Settings.recentLimit {
            recentProjects = Array(recentProjects.prefix(Settings.recentLimit))
        }
        extraPath.removeAll { $0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        envOverrides = envOverrides.filter { Settings.isAllowedEnvKey($0.key) }
        var seen = Set<String>()
        var cleaned: [String] = []
        for name in credentialProfiles {
            let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty && seen.insert(trimmed).inserted {
                cleaned.append(trimmed)
            }
        }
        credentialProfiles = Array(cleaned.prefix(Settings.credentialProfilesLimit))
    }

    func effectiveLang(preferred: [String] = Locale.preferredLanguages) -> String {
        Settings.resolveLanguage(mode: lang, preferred: preferred)
    }
}

// MARK: - Environment key policy

extension Settings {
    /// Substrings that mark an environment key as secret (case-insensitive).
    static let secretKeyParts: [String] = [
        "TOKEN", "SECRET", "PASSWORD", "PASSWD", "PASS", "PRIVATE_KEY", "CREDENTIAL",
        "CRED", "API_KEY", "ACCESS_KEY", "AUTH", "COOKIE", "SESSION", "BEARER", "SIGNATURE"
    ]

    /// Dangerous process variables that settings/overrides must never set.
    static let dangerousEnvKeys: Set<String> = [
        "PATH", "HOME", "SHELL", "IFS", "ENV", "BASH_ENV", "CDPATH", "GLOBIGNORE",
        "PROMPT_COMMAND", "USER", "LOGNAME", "TMPDIR", "TMP", "TEMP", "PWD", "OLDPWD",
        "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME",
        "XDG_RUNTIME_DIR", "GCONV_PATH", "LOCPATH", "NLSPATH", "HOSTALIASES"
    ]

    /// `^[A-Z_][A-Z0-9_]*$`
    static func isValidEnvKey(_ key: String) -> Bool {
        var chars = key.unicodeScalars[...]
        guard let first = chars.first, first == "_" || (first.value >= 65 && first.value <= 90) else {
            return false
        }
        chars = chars.dropFirst()
        return chars.allSatisfy { scalar in
            scalar == "_" || (scalar.value >= 65 && scalar.value <= 90) || (scalar.value >= 48 && scalar.value <= 57)
        }
    }

    /// Looks like a secret name; known tool keys are exempt.
    static func isSecretEnvKey(_ key: String) -> Bool {
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        if ToolEnv.isKnownToolKey(trimmed) { return false }
        let upper = key.uppercased()
        return secretKeyParts.contains { upper.contains($0) }
    }

    static func isDangerousEnvKey(_ key: String) -> Bool {
        let upper = key.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        return dangerousEnvKeys.contains(upper)
            || upper.hasPrefix("LD_")
            || upper.hasPrefix("DYLD_")
            || upper.hasPrefix("BASH_FUNC_")
    }

    /// Whether the key may be stored in settings and injected into a sidecar child.
    static func isAllowedEnvKey(_ key: String) -> Bool {
        isValidEnvKey(key) && !isSecretEnvKey(key) && !isDangerousEnvKey(key)
    }
}

// MARK: - Language

extension Settings {
    /// First non-empty locale value: starts with `zh` → `zh`, else `en`.
    static func detectLang(lcAll: String?, lcMessages: String?, lang: String?) -> String {
        for raw in [lcAll, lcMessages, lang] {
            guard let value = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !value.isEmpty else { continue }
            return value.lowercased().hasPrefix("zh") ? "zh" : "en"
        }
        return "en"
    }

    /// `system` follows the preferred UI languages (zh → zh, anything else → en).
    static func resolveLanguage(mode: String, preferred: [String] = Locale.preferredLanguages) -> String {
        switch mode {
        case "zh": return "zh"
        case "en": return "en"
        default:
            return preferred.first?.lowercased().hasPrefix("zh") == true ? "zh" : "en"
        }
    }
}

// MARK: - Persistence

extension Settings {
    static var defaultURL: URL {
        let fm = FileManager.default
        let base = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support")
        return base.appendingPathComponent("com.polypack.app", isDirectory: true).appendingPathComponent("settings.json")
    }

    /// Load settings; a missing or corrupt file yields normalized defaults.
    static func load(from url: URL = Settings.defaultURL) -> Settings {
        var settings: Settings
        if let data = try? Data(contentsOf: url), let decoded = try? JSONDecoder().decode(Settings.self, from: data) {
            settings = decoded
        } else {
            settings = Settings()
        }
        settings.normalize()
        return settings
    }

    /// Atomically persist normalized settings with mode 0600.
    static func save(_ settings: Settings, to url: URL = Settings.defaultURL) throws {
        var normalized = settings
        normalized.normalize()
        try AtomicFile.writeJSON(normalized, to: url)
    }

    /// Startup project to reopen (only when `startup == "restore"`).
    static func startupSelection(_ settings: Settings) -> RecentProject? {
        guard settings.startup == "restore" else { return nil }
        guard let entry = settings.lastProject, !entry.path.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return nil
        }
        return entry
    }

    /// Record a recent project: dedupe, newest first, at most `recentLimit`.
    mutating func recordRecent(path: String, config: Bool) {
        recentProjects.removeAll { $0.path == path && $0.config == config }
        recentProjects.insert(RecentProject(path: path, config: config), at: 0)
        if recentProjects.count > Settings.recentLimit {
            recentProjects = Array(recentProjects.prefix(Settings.recentLimit))
        }
    }

    mutating func removeRecent(path: String, config: Bool) {
        recentProjects.removeAll { $0.path == path && $0.config == config }
    }

    mutating func beginLastTask(label: String) {
        let trimmed = label.trimmingCharacters(in: .whitespacesAndNewlines)
        lastTask = trimmed.isEmpty ? nil : LastTask(label: trimmed, startedUnix: UInt64(Date().timeIntervalSince1970))
    }

    mutating func finishLastTask(label: String) {
        if lastTask?.label == label.trimmingCharacters(in: .whitespacesAndNewlines) {
            lastTask = nil
        }
    }
}
