import XCTest
@testable import PolyPack

final class SettingsTests: XCTestCase {
    private func tempURL(_ name: String = "settings.json") -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-settings-\(UUID().uuidString)", isDirectory: true)
            .appendingPathComponent(name)
    }

    // MARK: - Environment key policy

    func testEnvKeyClassification() {
        XCTAssertTrue(Settings.isValidEnvKey("FOO_BAR"))
        XCTAssertTrue(Settings.isValidEnvKey("_A1"))
        XCTAssertFalse(Settings.isValidEnvKey("foo"))
        XCTAssertFalse(Settings.isValidEnvKey("1A"))
        XCTAssertFalse(Settings.isValidEnvKey("A-B"))
        XCTAssertFalse(Settings.isValidEnvKey("A B"))
        XCTAssertFalse(Settings.isValidEnvKey(""))
        XCTAssertFalse(Settings.isValidEnvKey("Ä"))

        XCTAssertTrue(Settings.isSecretEnvKey("POLYPACK_WECHAT_CRED"))
        XCTAssertTrue(Settings.isSecretEnvKey("GITHUB_TOKEN"))
        XCTAssertTrue(Settings.isSecretEnvKey("MY_API_KEY"))
        XCTAssertTrue(Settings.isSecretEnvKey("DB_PASSWORD"))
        XCTAssertTrue(Settings.isSecretEnvKey("aws_secret_access_key"))
        XCTAssertFalse(Settings.isSecretEnvKey("VAULT_ADDR"))
        XCTAssertFalse(Settings.isSecretEnvKey("SOURCE_DATE_EPOCH"))
        XCTAssertFalse(Settings.isSecretEnvKey("POLYPACK_IOS_TEAM_ID"))
        XCTAssertFalse(Settings.isSecretEnvKey("POLYPACK_OPENBSD_SIGNIFY_KEY"))

        XCTAssertTrue(Settings.isDangerousEnvKey("PATH"))
        XCTAssertTrue(Settings.isDangerousEnvKey("HOME"))
        XCTAssertTrue(Settings.isDangerousEnvKey("TMPDIR"))
        XCTAssertTrue(Settings.isDangerousEnvKey("LD_PRELOAD"))
        XCTAssertTrue(Settings.isDangerousEnvKey("DYLD_INSERT_LIBRARIES"))
        XCTAssertTrue(Settings.isDangerousEnvKey("BASH_FUNC_foo%%"))
        XCTAssertTrue(Settings.isDangerousEnvKey(" path "))
        XCTAssertFalse(Settings.isDangerousEnvKey("PATH_EXTRA"))
        XCTAssertFalse(Settings.isDangerousEnvKey("CUSTOM_VAR"))

        XCTAssertTrue(Settings.isAllowedEnvKey("CUSTOM_VAR"))
        XCTAssertTrue(Settings.isAllowedEnvKey("SOURCE_DATE_EPOCH"))
        XCTAssertTrue(Settings.isAllowedEnvKey("VAULT_ADDR"))
        XCTAssertFalse(Settings.isAllowedEnvKey("PATH"))
        XCTAssertFalse(Settings.isAllowedEnvKey("GITHUB_TOKEN"))
        XCTAssertFalse(Settings.isAllowedEnvKey("POLYPACK_WECHAT_CRED"))
        XCTAssertFalse(Settings.isAllowedEnvKey("LD_PRELOAD"))
        XCTAssertFalse(Settings.isAllowedEnvKey("lower"))
    }

    func testAllKnownToolKeysAreAllowedInSettings() {
        let keys = ToolEnv.keys.map { $0.key }
        XCTAssertEqual(Set(keys).count, keys.count)
        for key in keys {
            XCTAssertTrue(Settings.isAllowedEnvKey(key), "tool key \(key) must be allowed in settings.json")
        }
    }

    // MARK: - Normalization

    func testNormalizeClampsAndStrips() {
        var settings = Settings(
            lang: "fr",
            theme: "neon",
            recentProjects: (0..<12).map { RecentProject(path: "/p/\($0)", config: false) } + [RecentProject(path: "  ", config: false)],
            extraPath: ["/opt/bin", "", "   "],
            envOverrides: ["VAULT_ADDR": "https://v", "API_TOKEN": "x", "LD_PRELOAD": "/l", "bad key": "y"],
            onboardingDone: true,
            credentialProfiles: ["a", " a ", "", "b", "vault-token"],
            mode: "weird",
            defaultProfile: "prod",
            startup: "everywhere",
            updateChannel: "nightly",
            lastProject: RecentProject(path: "   ", config: false),
            lastTask: LastTask(label: "  "),
            windowWidth: 100,
            windowHeight: 99_999,
            windowMaximized: true
        )
        settings.normalize()
        XCTAssertEqual(settings.lang, "system")
        XCTAssertEqual(settings.theme, "system")
        XCTAssertEqual(settings.mode, "simple")
        XCTAssertEqual(settings.defaultProfile, "local")
        XCTAssertEqual(settings.startup, "home")
        XCTAssertEqual(settings.updateChannel, "stable")
        XCTAssertEqual(settings.recentProjects.count, Settings.recentLimit)
        XCTAssertEqual(settings.recentProjects.first?.path, "/p/0")
        XCTAssertEqual(settings.extraPath, ["/opt/bin"])
        XCTAssertEqual(settings.envOverrides, ["VAULT_ADDR": "https://v"])
        XCTAssertEqual(settings.credentialProfiles, ["a", "b", "vault-token"])
        XCTAssertNil(settings.lastProject)
        XCTAssertNil(settings.lastTask)
        XCTAssertEqual(settings.windowWidth, Settings.minWindowWidth)
        XCTAssertEqual(settings.windowHeight, Settings.maxWindowDim)
        XCTAssertTrue(settings.windowMaximized)

        var tiny = Settings(windowWidth: -5, windowHeight: 0)
        tiny.normalize()
        XCTAssertEqual(tiny.windowWidth, 960)
        XCTAssertEqual(tiny.windowHeight, 640)

        var enums = Settings(lang: "zh", theme: "dark", mode: "advanced", defaultProfile: "ci", startup: "restore", updateChannel: "beta")
        enums.normalize()
        XCTAssertEqual(enums.lang, "zh")
        XCTAssertEqual(enums.theme, "dark")
        XCTAssertEqual(enums.mode, "advanced")
        XCTAssertEqual(enums.defaultProfile, "ci")
        XCTAssertEqual(enums.startup, "restore")
        XCTAssertEqual(enums.updateChannel, "beta")
    }

    func testCredentialProfilesCap() {
        var settings = Settings(credentialProfiles: (0..<80).map { "p\($0)" })
        settings.normalize()
        XCTAssertEqual(settings.credentialProfiles.count, Settings.credentialProfilesLimit)
        XCTAssertEqual(settings.credentialProfiles.first, "p0")
        XCTAssertEqual(settings.credentialProfiles.last, "p63")
    }

    // MARK: - Persistence

    func testSaveLoadRoundtripAndPermissions() throws {
        let url = tempURL("nested/settings.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent().deletingLastPathComponent()) }

        var settings = Settings()
        settings.lang = "zh"
        settings.theme = "dark"
        settings.envOverrides = [
            "VAULT_ADDR": "https://vault.example",
            "MY_TOKEN": "leak-me-not",
            "LD_PRELOAD": "/evil",
            "GOOD_VAR": "ok"
        ]
        settings.recentProjects = [
            RecentProject(path: "/a", config: false),
            RecentProject(path: "/b/polypack.toml", config: true)
        ]
        settings.credentialProfiles = ["publish-wechat", " publish-wechat ", "", "ops-key"]
        settings.extraPath = ["/opt/bin", "  "]
        settings.onboardingDone = true
        settings.startup = "restore"
        settings.lastProject = RecentProject(path: " /a ", config: false)
        settings.windowWidth = 500
        settings.windowHeight = 99_999
        settings.windowMaximized = true
        try Settings.save(settings, to: url)

        let raw = try String(contentsOf: url, encoding: .utf8)
        XCTAssertFalse(raw.contains("leak-me-not"))
        XCTAssertFalse(raw.contains("MY_TOKEN"))
        XCTAssertFalse(raw.contains("LD_PRELOAD"))
        XCTAssertTrue(raw.contains("\"onboarding_done\""))
        XCTAssertTrue(raw.contains("\"window_width\""))

        let attrs = try FileManager.default.attributesOfItem(atPath: url.path)
        let perms = (attrs[.posixPermissions] as? NSNumber)?.intValue ?? 0
        XCTAssertEqual(perms & 0o777, 0o600)

        let loaded = Settings.load(from: url)
        XCTAssertEqual(loaded.lang, "zh")
        XCTAssertEqual(loaded.theme, "dark")
        XCTAssertEqual(loaded.envOverrides, ["VAULT_ADDR": "https://vault.example", "GOOD_VAR": "ok"])
        XCTAssertEqual(loaded.recentProjects, settings.recentProjects)
        XCTAssertEqual(loaded.credentialProfiles, ["publish-wechat", "ops-key"])
        XCTAssertEqual(loaded.extraPath, ["/opt/bin"])
        XCTAssertEqual(loaded.windowWidth, 960)
        XCTAssertEqual(loaded.windowHeight, 10_000)
        XCTAssertTrue(loaded.onboardingDone)
        XCTAssertTrue(loaded.windowMaximized)
        XCTAssertEqual(loaded.lastProject, RecentProject(path: "/a", config: false))
        XCTAssertEqual(Settings.startupSelection(loaded), RecentProject(path: "/a", config: false))
    }

    func testLoadMissingOrCorruptFallsBackToDefaults() throws {
        let missing = tempURL("missing.json")
        let defaults = Settings.load(from: missing)
        XCTAssertEqual(defaults, Settings())
        XCTAssertEqual(defaults.windowWidth, 1180)
        XCTAssertEqual(defaults.windowHeight, 760)
        XCTAssertEqual(defaults.lang, "system")
        XCTAssertEqual(defaults.theme, "system")
        XCTAssertFalse(defaults.onboardingDone)

        let corrupt = tempURL("corrupt.json")
        try FileManager.default.createDirectory(at: corrupt.deletingLastPathComponent(), withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: corrupt.deletingLastPathComponent()) }
        try Data("\u{7B}not valid json".utf8).write(to: corrupt)
        XCTAssertEqual(Settings.load(from: corrupt), Settings())
    }

    func testLegacyDecoding() throws {
        let json = """
        {"lang":"en","recent_projects":["/legacy/a","/legacy/b"],"window_width":10,"last_task":{"label":" build ","started_unix":123},"unknown_field":true}
        """
        let decoded = try JSONDecoder().decode(Settings.self, from: Data(json.utf8))
        XCTAssertEqual(decoded.lang, "en")
        XCTAssertEqual(decoded.recentProjects, [
            RecentProject(path: "/legacy/a", config: false),
            RecentProject(path: "/legacy/b", config: false)
        ])
        XCTAssertEqual(decoded.lastTask, LastTask(label: " build ", startedUnix: 123))
        var normalized = decoded
        normalized.normalize()
        XCTAssertEqual(normalized.windowWidth, 960)
        XCTAssertEqual(normalized.lastTask?.label, "build")
        XCTAssertEqual(normalized.theme, "system")

        let emptyLegacy = try JSONDecoder().decode(RecentProject.self, from: Data("{\"path\":\"/x\"}".utf8))
        XCTAssertEqual(emptyLegacy, RecentProject(path: "/x", config: false))
        let emptyTask = try JSONDecoder().decode(LastTask.self, from: Data("{}".utf8))
        XCTAssertEqual(emptyTask, LastTask(label: "", startedUnix: 0))
    }

    // MARK: - Recent / task / language

    func testRecordAndRemoveRecent() {
        var settings = Settings()
        settings.recordRecent(path: "/a", config: false)
        settings.recordRecent(path: "/b", config: false)
        settings.recordRecent(path: "/a", config: false)
        XCTAssertEqual(settings.recentProjects.map { $0.path }, ["/a", "/b"])
        settings.recordRecent(path: "/a", config: true)
        XCTAssertEqual(settings.recentProjects.map { $0.path }, ["/a", "/a", "/b"])
        XCTAssertEqual(settings.recentProjects.filter { $0.config }.count, 1)
        settings.removeRecent(path: "/a", config: false)
        XCTAssertEqual(settings.recentProjects, [RecentProject(path: "/a", config: true), RecentProject(path: "/b", config: false)])

        for i in 0..<15 { settings.recordRecent(path: "/p/\(i)", config: false) }
        XCTAssertEqual(settings.recentProjects.count, Settings.recentLimit)
        XCTAssertEqual(settings.recentProjects.first?.path, "/p/14")
    }

    func testLastTaskHelpers() {
        var settings = Settings()
        settings.beginLastTask(label: "  polypack build  ")
        XCTAssertEqual(settings.lastTask?.label, "polypack build")
        XCTAssertGreaterThan(settings.lastTask?.startedUnix ?? 0, 0)
        settings.finishLastTask(label: "other")
        XCTAssertNotNil(settings.lastTask)
        settings.finishLastTask(label: "polypack build ")
        XCTAssertNil(settings.lastTask)
        settings.beginLastTask(label: "   ")
        XCTAssertNil(settings.lastTask)
    }

    func testStartupSelection() {
        var settings = Settings(startup: "restore", lastProject: RecentProject(path: "/a", config: false))
        XCTAssertEqual(Settings.startupSelection(settings), RecentProject(path: "/a", config: false))
        settings.startup = "home"
        XCTAssertNil(Settings.startupSelection(settings))
        settings.startup = "restore"
        settings.lastProject = RecentProject(path: "   ", config: false)
        XCTAssertNil(Settings.startupSelection(settings))
        settings.lastProject = nil
        XCTAssertNil(Settings.startupSelection(settings))
    }

    func testLanguageResolution() {
        XCTAssertEqual(Settings.resolveLanguage(mode: "zh", preferred: ["en-US"]), "zh")
        XCTAssertEqual(Settings.resolveLanguage(mode: "en", preferred: ["zh-Hans"]), "en")
        XCTAssertEqual(Settings.resolveLanguage(mode: "system", preferred: ["zh-Hans-CN", "en-US"]), "zh")
        XCTAssertEqual(Settings.resolveLanguage(mode: "system", preferred: ["en-US"]), "en")
        XCTAssertEqual(Settings.resolveLanguage(mode: "system", preferred: []), "en")
        XCTAssertEqual(Settings.resolveLanguage(mode: "bogus", preferred: ["zh"]), "zh")

        XCTAssertEqual(Settings.detectLang(lcAll: "zh_CN.UTF-8", lcMessages: "en_US", lang: "en"), "zh")
        XCTAssertEqual(Settings.detectLang(lcAll: "  ", lcMessages: "en_US.UTF-8", lang: "zh"), "en")
        XCTAssertEqual(Settings.detectLang(lcAll: nil, lcMessages: nil, lang: "zh_CN"), "zh")
        XCTAssertEqual(Settings.detectLang(lcAll: nil, lcMessages: nil, lang: nil), "en")

        let settings = Settings(lang: "system")
        XCTAssertEqual(settings.effectiveLang(preferred: ["zh-Hant"]), "zh")
        XCTAssertEqual(settings.effectiveLang(preferred: ["de-DE"]), "en")
    }
}
