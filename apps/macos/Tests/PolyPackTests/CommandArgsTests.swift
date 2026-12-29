import XCTest
@testable import PolyPack

final class CommandArgsTests: XCTestCase {
    // MARK: - Build

    func testBuildArgs() {
        let plan = BuildPlan(
            config: "/p/polypack.toml", profile: "local", targets: ["web", " ", "android"],
            allReachable: false, workspace: false, app: nil
        )
        XCTAssertEqual(CommandArgs.buildArgs(plan), [
            "build", "--config", "/p/polypack.toml",
            "--target", "web", "--target", "android",
            "--profile", "local"
        ])

        var all = BuildPlan(config: "c", profile: "  ", targets: ["web"], allReachable: true, workspace: false, app: nil)
        XCTAssertEqual(CommandArgs.buildArgs(all), ["build", "--config", "c", "--target", "all", "--profile", "local"])
        all.allReachable = false
        XCTAssertEqual(CommandArgs.buildArgs(all), ["build", "--config", "c", "--target", "web", "--profile", "local"])

        var ws = BuildPlan(config: "c", profile: "ci", targets: [], allReachable: false, workspace: true, app: nil)
        XCTAssertEqual(CommandArgs.buildArgs(ws), ["build", "--config", "c", "--workspace", "--profile", "ci"])
        ws.app = "  "
        XCTAssertEqual(CommandArgs.buildArgs(ws), ["build", "--config", "c", "--workspace", "--profile", "ci"])
        ws.app = "apps/demo"
        XCTAssertEqual(CommandArgs.buildArgs(ws), ["build", "--config", "c", "--app", "apps/demo", "--profile", "ci"])
    }

    func testShellQuoteAndEquivalentCommand() {
        XCTAssertEqual(CommandArgs.shellQuote("abc/def.txt"), "abc/def.txt")
        XCTAssertEqual(CommandArgs.shellQuote("a=b@c+d:e-f"), "a=b@c+d:e-f")
        XCTAssertEqual(CommandArgs.shellQuote("a b"), "'a b'")
        XCTAssertEqual(CommandArgs.shellQuote("it's"), "'it'\\''s'")
        XCTAssertEqual(CommandArgs.shellQuote(""), "''")
        XCTAssertEqual(CommandArgs.shellQuote("a$b"), "'a$b'")
        XCTAssertEqual(CommandArgs.shellQuote("中文"), "'中文'")
        XCTAssertEqual(CommandArgs.shellQuote("line\nbreak"), "'line\nbreak'")

        let plan = BuildPlan(
            config: "/My Projects/polypack.toml", profile: "local", targets: ["web"],
            allReachable: false, workspace: false, app: nil
        )
        XCTAssertEqual(
            CommandArgs.equivalentCommand(plan),
            "polypack build --config '/My Projects/polypack.toml' --target web --profile local"
        )
    }

    // MARK: - Init

    func testTemplateMetadata() {
        XCTAssertEqual(CommandArgs.Template.allCases, [.app, .watchos])
        XCTAssertEqual(CommandArgs.Template.app.defaultName, "polypack-app")
        XCTAssertEqual(CommandArgs.Template.watchos.defaultName, "polypack-watch")
        XCTAssertEqual(CommandArgs.Template.app.defaultVersion, "0.1.0")
        XCTAssertEqual(CommandArgs.Template.app.files.count, 12)
        XCTAssertEqual(CommandArgs.Template.watchos.files.count, 10)
        XCTAssertTrue(CommandArgs.Template.app.files.contains("polypack.toml"))
        XCTAssertTrue(CommandArgs.Template.watchos.files.contains("WatchApp/CoreBridge.swift"))
    }

    func testNameAndVersionValidation() {
        XCTAssertNil(CommandArgs.nameError("My App"))
        XCTAssertNil(CommandArgs.nameError("我的应用"))
        XCTAssertNil(CommandArgs.nameError("App (beta)"))
        XCTAssertNil(CommandArgs.nameError("app_v1.0+2"))
        for bad in ["", "   ", " leading", "trailing ", ".hidden", "-dash", "trail.", "trail-", "a/b", "a@b", "a\tb", "a\nb"] {
            XCTAssertNotNil(CommandArgs.nameError(bad), "expected name rejection for \(bad)")
        }
        XCTAssertNotNil(CommandArgs.nameError(" leading"))
        XCTAssertNotNil(CommandArgs.nameError("trailing "))

        XCTAssertNil(CommandArgs.versionError("1.2.3"))
        XCTAssertNil(CommandArgs.versionError("0.1.0-beta.1"))
        XCTAssertNil(CommandArgs.versionError("1.2.3+build.5"))
        XCTAssertTrue(CommandArgs.versionIsValid("10.20.30-rc.1+sha.abc"))
        for bad in ["", "   ", "1.2", "1.2.3.4", "v1.2.3", "1.2.x", "1.2.3 beta", "1..3", "1.2.3-测试"] {
            XCTAssertNotNil(CommandArgs.versionError(bad), "expected version rejection for \(bad)")
            XCTAssertFalse(CommandArgs.versionIsValid(bad), "expected versionIsValid false for \(bad)")
        }
    }

    func testTargetDirErrorsAndConflicts() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-init-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let file = dir.appendingPathComponent("existing.txt")
        try Data("x".utf8).write(to: file)

        XCTAssertNotNil(CommandArgs.targetDirError(""))
        XCTAssertNotNil(CommandArgs.targetDirError(file.path))
        XCTAssertNil(CommandArgs.targetDirError(dir.path))
        XCTAssertNil(CommandArgs.targetDirError(dir.appendingPathComponent("new").path))

        XCTAssertEqual(CommandArgs.conflicts(dir: dir.path, template: .app), [])
        try Data("".utf8).write(to: dir.appendingPathComponent("polypack.toml"))
        try Data("".utf8).write(to: dir.appendingPathComponent(".gitignore"))
        XCTAssertEqual(CommandArgs.conflicts(dir: dir.path, template: .app), [".gitignore", "polypack.toml"])
        XCTAssertEqual(CommandArgs.conflicts(dir: dir.path, template: .watchos), [".gitignore", "polypack.toml"])
        XCTAssertEqual(CommandArgs.conflicts(dir: dir.appendingPathComponent("absent").path, template: .app), [])
    }

    func testInitArgsAndReport() {
        XCTAssertEqual(
            CommandArgs.initArgs(template: .app, name: "My App", version: "0.1.0", dir: "/tmp/x", force: false),
            ["init", "--target", "app", "--name", "My App", "--version", "0.1.0", "/tmp/x"]
        )
        XCTAssertEqual(
            CommandArgs.initArgs(template: .watchos, name: "w", version: "1.0.0", dir: "/tmp/w", force: true),
            ["init", "--target", "watchos", "--name", "w", "--version", "1.0.0", "--force", "/tmp/w"]
        )
        let events = [
            JSONValue(any: ["event": "other"]),
            JSONValue(any: [
                "event": "init", "target": "app", "root": "/work/demo",
                "package": ["name": "polypack-app", "version": "0.1.0"],
                "files": ["polypack.toml", "README.md"]
            ])
        ]
        let report = CommandArgs.InitReport.fromEvents(events)
        XCTAssertEqual(report, CommandArgs.InitReport(
            target: "app", root: "/work/demo", packageName: "polypack-app",
            packageVersion: "0.1.0", files: ["polypack.toml", "README.md"]
        ))
        XCTAssertNil(CommandArgs.InitReport.fromEvents([]))
        XCTAssertNil(CommandArgs.InitReport.fromEvents([JSONValue(any: ["event": "init", "target": "app"])]))
    }

    // MARK: - Publish

    func testPublishArgs() {
        let full = CommandArgs.PublishInput(
            config: "/p/polypack.toml",
            target: " wechat ",
            channel: " production ",
            appid: " wx123 ",
            version: " 1.2.0 ",
            description: "  hello  ",
            package: "/p/out.zip",
            credentialEnv: "POLYPACK_WECHAT_CRED",
            materials: .metadataDir(root: "/p/meta", locale: " zh-CN "),
            apiBase: " https://api.example.com ",
            dryRun: true
        )
        XCTAssertEqual(CommandArgs.publishArgs(full), [
            "publish", "--config", "/p/polypack.toml", "--target", "wechat",
            "--channel", "production", "--appid", "wx123", "--version", "1.2.0",
            "--description", "hello", "--package", "/p/out.zip",
            "--credential", "env:POLYPACK_WECHAT_CRED",
            "--metadata-dir", "/p/meta", "--metadata-locale", "zh-CN",
            "--api-base", "https://api.example.com", "--dry-run"
        ])

        let minimal = CommandArgs.PublishInput(
            config: "c", target: "douyin", channel: "  ", appid: "a", version: "1.0.0",
            description: "   ", package: nil, credentialEnv: "   ",
            materials: .none, apiBase: nil, dryRun: false
        )
        XCTAssertEqual(CommandArgs.publishArgs(minimal), [
            "publish", "--config", "c", "--target", "douyin", "--appid", "a", "--version", "1.0.0"
        ])

        let fileMaterials = CommandArgs.PublishInput(
            config: "c", target: "alipay", channel: "", appid: "a", version: "1.0.0",
            description: "", package: "", credentialEnv: nil,
            materials: .materialsFile(path: "/p/m.json"), apiBase: nil, dryRun: false
        )
        XCTAssertEqual(CommandArgs.publishArgs(fileMaterials), [
            "publish", "--config", "c", "--target", "alipay", "--appid", "a", "--version", "1.0.0",
            "--materials", "/p/m.json"
        ])

        XCTAssertEqual(CommandArgs.credentialRef(envVar: " POLYPACK_WECHAT_CRED "), "env:POLYPACK_WECHAT_CRED")
        XCTAssertEqual(
            CommandArgs.checkMetadataArgs(config: "c", channel: " production ", metadataRoot: "/m"),
            ["publish", "--config", "c", "--check-metadata", "--channel", "production", "--metadata-dir", "/m"]
        )
    }

    // MARK: - Release / update

    func testReleaseArgs() {
        let full = CommandArgs.ReleaseInput(
            config: "c",
            targets: ["linux", " web ", ""],
            repo: "https://repo.example",
            globalCredential: "env:GLOBAL",
            targetCredentials: [
                ("linux", "env:LINUX"), (" ", "env:X"), ("web", "  "), ("android", " env:ANDROID ")
            ],
            dryRun: true,
            changed: true
        )
        XCTAssertEqual(CommandArgs.releaseArgs(full), [
            "release", "--config", "c", "--target", "linux", "--target", "web",
            "--repo", "https://repo.example", "--credential", "env:GLOBAL",
            "--credential", "linux=env:LINUX", "--credential", "android=env:ANDROID",
            "--dry-run", "--changed"
        ])
        XCTAssertEqual(CommandArgs.releaseArgs(CommandArgs.ReleaseInput(config: "c")), ["release", "--config", "c"])
    }

    func testUpdateArgs() {
        let full = CommandArgs.UpdateManifestInput(
            channel: " stable ", version: "1.2.3", notes: "bug fixes",
            baseUrl: "https://dl.example.com", platform: "macos", arch: "universal",
            packageDir: "/pkg", artifact: "app.tar.gz", artifactSignature: "app.tar.gz.sig",
            output: "latest.json", credential: "env:UPDATE_KEY", pubDate: "2026-01-01T00:00:00Z"
        )
        XCTAssertEqual(CommandArgs.updateManifestArgs(full), [
            "update", "manifest", "--channel", "stable", "--version", "1.2.3",
            "--notes", "bug fixes", "--base-url", "https://dl.example.com",
            "--platform", "macos", "--arch", "universal", "--package-dir", "/pkg",
            "--artifact", "app.tar.gz", "--artifact-signature", "app.tar.gz.sig",
            "--output", "latest.json", "--credential", "env:UPDATE_KEY",
            "--pub-date", "2026-01-01T00:00:00Z"
        ])
        let minimal = CommandArgs.UpdateManifestInput(
            channel: "beta", version: "1.0.0", notes: " ", baseUrl: "", platform: "", arch: "",
            packageDir: "", artifact: "", artifactSignature: "", output: "", credential: "", pubDate: ""
        )
        XCTAssertEqual(CommandArgs.updateManifestArgs(minimal), [
            "update", "manifest", "--channel", "beta", "--version", "1.0.0",
            "--base-url", "", "--platform", "", "--arch", "", "--package-dir", ""
        ])

        XCTAssertEqual(
            CommandArgs.updateCheckArgs(CommandArgs.UpdateCheckInput(manifest: "m.json", signature: "m.sig", trustRoot: "k.pub")),
            ["update", "check", "--manifest", "m.json", "--signature", "m.sig", "--trust-root", "k.pub"]
        )
        XCTAssertEqual(
            CommandArgs.updateCheckArgs(CommandArgs.UpdateCheckInput(manifest: "m.json", signature: " ", trustRoot: "")),
            ["update", "check", "--manifest", "m.json"]
        )
    }

    // MARK: - Retry / history / deploy

    func testRetrySignArgs() {
        XCTAssertEqual(
            CommandArgs.retrySignArgs(CommandArgs.RetrySignRequest(config: "c")),
            ["retry", "--from", "sign", "--config", "c", "--target", "android"]
        )
        var ws = CommandArgs.RetrySignRequest(config: "c", target: "linux")
        ws.workspace = true
        XCTAssertEqual(
            CommandArgs.retrySignArgs(ws),
            ["retry", "--from", "sign", "--config", "c", "--target", "linux", "--workspace"]
        )
        var full = CommandArgs.RetrySignRequest(
            config: "c", target: " harmony", input: "/in.aab", out: "/out.aab",
            credential: "env:KEY", workspace: true, app: "apps/demo"
        )
        full.target = " harmony"
        XCTAssertEqual(CommandArgs.retrySignArgs(full), [
            "retry", "--from", "sign", "--config", "c", "--target", "harmony",
            "--app", "apps/demo", "--input", "/in.aab", "--out", "/out.aab", "--credential", "env:KEY"
        ])
        var blankApp = CommandArgs.RetrySignRequest(config: "c", target: "ios", workspace: true, app: "  ")
        blankApp.workspace = true
        XCTAssertEqual(
            CommandArgs.retrySignArgs(blankApp),
            ["retry", "--from", "sign", "--config", "c", "--target", "ios", "--workspace"]
        )
    }

    func testHistoryAndDeployArgs() {
        XCTAssertEqual(
            CommandArgs.historyArgs(config: "c", target: " web "),
            ["history", "--config", "c", "--limit", "20", "--target", "web"]
        )
        XCTAssertEqual(
            CommandArgs.historyArgs(config: "c", target: nil, limit: 50),
            ["history", "--config", "c", "--limit", "50"]
        )
        XCTAssertEqual(
            CommandArgs.historyArgs(config: "c", target: "  ", limit: 5),
            ["history", "--config", "c", "--limit", "5"]
        )
        XCTAssertEqual(
            CommandArgs.deployLineLiffArgs(dir: "/d", config: "c"),
            ["deploy", "line-liff", "--dir", "/d", "--config", "c"]
        )
    }
}
