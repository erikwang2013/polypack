import XCTest
@testable import PolyPack

final class ToolEnvTests: XCTestCase {
    // MARK: - ToolEnv metadata & validation

    func testToolEnvKeyCatalog() {
        XCTAssertEqual(ToolEnv.keys.count, 26)
        XCTAssertEqual(Set(ToolEnv.keys.map { $0.key }).count, ToolEnv.keys.count)
        for item in ToolEnv.keys {
            XCTAssertFalse(item.label(lang: "zh").isEmpty)
            XCTAssertFalse(item.label(lang: "en").isEmpty)
            XCTAssertEqual(item.label(lang: "zh"), item.zh)
            XCTAssertEqual(item.label(lang: "en"), item.en)
            XCTAssertTrue(Settings.isAllowedEnvKey(item.key), "\(item.key) must be allowed in settings")
        }
        XCTAssertEqual(ToolEnv.meta(for: "ANDROID_HOME")?.kind, .dir)
        XCTAssertEqual(ToolEnv.meta(for: "POLYPACK_APKSIGNER")?.kind, .file)
        XCTAssertEqual(ToolEnv.meta(for: "SOURCE_DATE_EPOCH")?.kind, .epoch)
        XCTAssertEqual(ToolEnv.meta(for: "VAULT_ADDR")?.kind, .text)
        XCTAssertNil(ToolEnv.meta(for: "UNKNOWN_KEY"))
        XCTAssertTrue(ToolEnv.isKnownToolKey("ANDROID_HOME"))
        XCTAssertFalse(ToolEnv.isKnownToolKey("UNKNOWN_KEY"))
        XCTAssertTrue(ToolEnv.isToolPathKey("ANDROID_HOME"))
        XCTAssertTrue(ToolEnv.isToolPathKey("POLYPACK_APKSIGNER"))
        XCTAssertFalse(ToolEnv.isToolPathKey("SOURCE_DATE_EPOCH"))
        XCTAssertFalse(ToolEnv.isToolPathKey("VAULT_ADDR"))
        XCTAssertFalse(ToolEnv.isToolPathKey("UNKNOWN_KEY"))
    }

    func testExpandTilde() {
        XCTAssertEqual(ToolEnv.expandTilde("~/bin", home: "/Users/me"), "/Users/me/bin")
        XCTAssertEqual(ToolEnv.expandTilde("~/bin", home: "/Users/me/"), "/Users/me/bin")
        XCTAssertEqual(ToolEnv.expandTilde("~", home: "/Users/me"), "/Users/me")
        XCTAssertEqual(ToolEnv.expandTilde("~/x", home: "/"), "/x")
        XCTAssertEqual(ToolEnv.expandTilde("~other/x", home: "/Users/me"), "~other/x")
        XCTAssertEqual(ToolEnv.expandTilde("/abs", home: "/Users/me"), "/abs")
        XCTAssertEqual(ToolEnv.expandTilde("a/~/b", home: "/Users/me"), "a/~/b")
        XCTAssertEqual(ToolEnv.expandTilde("~/x", home: nil), "~/x")
        XCTAssertEqual(ToolEnv.expandTilde("~/x", home: "   "), "~/x")
    }

    func testValidateToolOverride() {
        XCTAssertNil(ToolEnv.validate(key: "ANDROID_HOME", value: "/opt/sdk"))
        XCTAssertNil(ToolEnv.validate(key: "ANDROID_HOME", value: "~/sdk"))
        XCTAssertNil(ToolEnv.validate(key: "ANDROID_HOME", value: "~sdk"))
        XCTAssertNil(ToolEnv.validate(key: "SOURCE_DATE_EPOCH", value: "1700000000"))
        XCTAssertNil(ToolEnv.validate(key: "SOURCE_DATE_EPOCH", value: "0"))
        XCTAssertNil(ToolEnv.validate(key: "VAULT_ADDR", value: "https://vault.example"))
        XCTAssertNil(ToolEnv.validate(key: "POLYPACK_IOS_TEAM_ID", value: "ABCDE12345"))
        XCTAssertNil(ToolEnv.validate(key: "CUSTOM_VAR", value: "anything"))

        XCTAssertEqual(ToolEnv.validate(key: "GITHUB_TOKEN", value: "/x"), .secretKey)
        XCTAssertEqual(ToolEnv.validate(key: "POLYPACK_WECHAT_CRED", value: "x"), .secretKey)
        XCTAssertEqual(ToolEnv.validate(key: "MY_API_KEY", value: "/x"), .secretKey)
        XCTAssertEqual(ToolEnv.validate(key: "lower", value: "/x"), .invalidKey)
        XCTAssertEqual(ToolEnv.validate(key: "A-B", value: "/x"), .invalidKey)
        XCTAssertEqual(ToolEnv.validate(key: "", value: "/x"), .invalidKey)
        XCTAssertEqual(ToolEnv.validate(key: "ANDROID_HOME", value: "  "), .empty)
        XCTAssertEqual(ToolEnv.validate(key: "VAULT_ADDR", value: ""), .empty)
        XCTAssertEqual(ToolEnv.validate(key: "VAULT_ADDR", value: "a\nb"), .invalidChars)
        XCTAssertEqual(ToolEnv.validate(key: "POLYPACK_IOS_TEAM_ID", value: "a\tb"), .invalidChars)
        XCTAssertEqual(ToolEnv.validate(key: "ANDROID_HOME", value: "opt/sdk"), .notAbsolutePath)
        XCTAssertEqual(ToolEnv.validate(key: "POLYPACK_APKSIGNER", value: "apksigner"), .notAbsolutePath)
        XCTAssertEqual(ToolEnv.validate(key: "VAULT_CACERT", value: "ca.pem"), .notAbsolutePath)
        XCTAssertEqual(ToolEnv.validate(key: "SOURCE_DATE_EPOCH", value: "abc"), .invalidEpoch)
        XCTAssertEqual(ToolEnv.validate(key: "SOURCE_DATE_EPOCH", value: "-1"), .invalidEpoch)
        XCTAssertEqual(ToolEnv.validate(key: "SOURCE_DATE_EPOCH", value: "1.5"), .invalidEpoch)
        XCTAssertEqual(ToolEnv.validate(key: "SOURCE_DATE_EPOCH", value: "99999999999999999999999"), .invalidEpoch)

        for error in [
            EnvValueError.secretKey, .invalidKey, .empty, .invalidChars, .notAbsolutePath, .invalidEpoch
        ] {
            let zh = error.message(lang: "zh", key: "SOME_KEY")
            let en = error.message(lang: "en", key: "SOME_KEY")
            XCTAssertFalse(zh.isEmpty)
            XCTAssertFalse(en.isEmpty)
            XCTAssertTrue(zh.contains("SOME_KEY"))
            XCTAssertTrue(en.contains("SOME_KEY"))
        }
        XCTAssertTrue(EnvValueError.secretKey.message(lang: "zh", key: "K").contains("settings.json"))
        XCTAssertTrue(EnvValueError.secretKey.message(lang: "en", key: "K").contains("settings.json"))
    }

    func testEffectivePathHelpers() {
        XCTAssertEqual(
            ToolEnv.effectivePathDirs(baseline: "/usr/bin:/bin::/usr/local/bin", extra: [" /opt/a ", "", "/opt/b "]),
            ["/opt/a", "/opt/b", "/usr/bin", "/bin", "/usr/local/bin"]
        )
        XCTAssertEqual(
            ToolEnv.effectivePathString(baseline: "/usr/bin:/bin", extra: ["/opt/a"]),
            "/opt/a:/usr/bin:/bin"
        )
        XCTAssertEqual(ToolEnv.effectivePathDirs(baseline: "", extra: []), [])
        XCTAssertEqual(ToolEnv.effectivePathString(baseline: "", extra: []), "")

        XCTAssertEqual(
            ToolEnv.formatPathSources(baseline: "/usr/bin:/bin", extra: [" /opt/a ", ""], lang: "zh"),
            "[补全] /opt/a\n[继承] /usr/bin\n[继承] /bin"
        )
        XCTAssertEqual(
            ToolEnv.formatPathSources(baseline: "/usr/bin", extra: ["/opt/a"], lang: "en"),
            "[prepended] /opt/a\n[inherited] /usr/bin"
        )
        XCTAssertEqual(
            ToolEnv.formatPathSources(baseline: "", extra: [], lang: "en"),
            "[inherited] (baseline PATH is empty)"
        )
        XCTAssertEqual(
            ToolEnv.formatPathSources(baseline: "", extra: [], lang: "zh"),
            "[继承] （基线 PATH 为空）"
        )
    }

    // MARK: - Sidecar environment & helpers

    func testBuildEnvironmentAllowlistAndOverrides() {
        let baseline = [
            "PATH": "/usr/bin:/bin",
            "HOME": "/Users/me",
            "LANG": "zh_CN.UTF-8",
            "USER": "me",
            "SECRET_THING": "leak",
            "DYLD_INSERT_LIBRARIES": "/evil.dylib",
            "POLYPACK_BIN": "/custom/bin"
        ]
        let env = Sidecar.buildEnvironment(
            baseline: baseline,
            home: "/fallback",
            extraPath: [" /opt/extra ", "~/bin", "", "~/bin"],
            envOverrides: [
                "VAULT_ADDR": "https://vault.example",
                "ANDROID_HOME": "~/android-sdk",
                "SOURCE_DATE_EPOCH": "1700000000",
                "MY_TOKEN": "leak-token",
                "LD_PRELOAD": "/evil.so",
                "PATH": "/evil",
                "EMPTY_VAR": "",
                "bad key": "x"
            ],
            taskEnv: [
                "POLYPACK_WECHAT_CRED": "secret-value",
                "SOURCE_DATE_EPOCH": "42",
                "LD_PRELOAD": "/evil.so",
                "DYLD_FOO": "x",
                "PATH": "/evil",
                "TMPDIR": "/evil",
                "lower": "x",
                "EMPTY": "",
                "CUSTOM_FLAG": "1"
            ]
        )
        XCTAssertEqual(env["PATH"], "/opt/extra:/Users/me/bin:/Users/me/bin:/usr/bin:/bin")
        XCTAssertEqual(env["HOME"], "/Users/me")
        XCTAssertEqual(env["LANG"], "zh_CN.UTF-8")
        XCTAssertEqual(env["USER"], "me")
        XCTAssertNil(env["SECRET_THING"])
        XCTAssertNil(env["DYLD_INSERT_LIBRARIES"])
        XCTAssertNil(env["POLYPACK_BIN"])
        XCTAssertEqual(env["VAULT_ADDR"], "https://vault.example")
        XCTAssertEqual(env["ANDROID_HOME"], "/Users/me/android-sdk")
        XCTAssertEqual(env["SOURCE_DATE_EPOCH"], "42")
        XCTAssertNil(env["MY_TOKEN"])
        XCTAssertNil(env["LD_PRELOAD"])
        XCTAssertNil(env["EMPTY_VAR"])
        XCTAssertNil(env["bad key"])
        XCTAssertEqual(env["POLYPACK_WECHAT_CRED"], "secret-value")
        XCTAssertNil(env["DYLD_FOO"])
        XCTAssertNil(env["TMPDIR"])
        XCTAssertNil(env["lower"])
        XCTAssertNil(env["EMPTY"])
        XCTAssertEqual(env["CUSTOM_FLAG"], "1")
    }

    func testBuildEnvironmentFallbacks() {
        let env = Sidecar.buildEnvironment(
            baseline: [:], home: "/Users/fallback", extraPath: [], envOverrides: [:], taskEnv: [:]
        )
        XCTAssertEqual(env["HOME"], "/Users/fallback")
        XCTAssertEqual(env["PATH"], Sidecar.defaultPath)
        XCTAssertEqual(env.count, 2)

        let emptyBaseline = Sidecar.buildEnvironment(
            baseline: ["PATH": "", "HOME": ""], home: "/Users/fallback", extraPath: [], envOverrides: [:], taskEnv: [:]
        )
        XCTAssertEqual(emptyBaseline["HOME"], "/Users/fallback")
        XCTAssertEqual(emptyBaseline["PATH"], Sidecar.defaultPath)

        let withExtra = Sidecar.buildEnvironment(
            baseline: [:], home: "/Users/fallback", extraPath: ["/opt/x"], envOverrides: [:], taskEnv: [:]
        )
        XCTAssertEqual(withExtra["PATH"], "/opt/x:/usr/bin:/bin:/usr/sbin:/sbin")

        XCTAssertEqual(Sidecar.defaultPath, "/usr/bin:/bin:/usr/sbin:/sbin")
        XCTAssertEqual(Sidecar.stderrTailLimit, 64 * 1024)
        XCTAssertTrue(Sidecar.envAllowlist.contains("PATH"))
        XCTAssertTrue(Sidecar.envAllowlist.contains("__CF_USER_TEXT_ENCODING"))
        XCTAssertFalse(Sidecar.envAllowlist.contains("DYLD_INSERT_LIBRARIES"))
        XCTAssertFalse(Sidecar.envAllowlist.contains("POLYPACK_BIN"))
        XCTAssertFalse(Sidecar.envAllowlist.contains("GITHUB_TOKEN"))
    }

    func testSidecarHelpers() throws {
        XCTAssertEqual(Sidecar.envLines(["B": "2", "A": "1", "C": ""]), ["A=1", "B=2", "C="])
        XCTAssertEqual(Sidecar.makeArgs(["build", "--config", "c"]), ["build", "--config", "c", "--json"])
        XCTAssertEqual(Sidecar.makeArgs(["build", "--json"]), ["build", "--json"])
        XCTAssertEqual(Sidecar.makeArgs(["--version"], appendJson: false), ["--version"])
        XCTAssertEqual(Sidecar.makeArgs([]), ["--json"])

        let base = FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-cwd-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: base) }
        try FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        let file = base.appendingPathComponent("file.txt")
        try Data("x".utf8).write(to: file)

        XCTAssertNoThrow(try Sidecar.validateCwd(base))
        XCTAssertThrowsError(try Sidecar.validateCwd(file)) { XCTAssertNotNil($0 as? ServiceError) }
        XCTAssertThrowsError(try Sidecar.validateCwd(base.appendingPathComponent("missing"))) { XCTAssertNotNil($0 as? ServiceError) }
    }
}
