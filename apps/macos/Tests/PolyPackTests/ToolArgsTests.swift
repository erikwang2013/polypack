import XCTest
@testable import PolyPack

final class ToolArgsTests: XCTestCase {
    private func minimalIndex() -> PluginArgs.IndexInput {
        PluginArgs.IndexInput(
            index: "/idx.json", indexSignature: "", revocations: "", revocationsSignature: "",
            trustRoot: "keyring", revocationsTrustRoot: "env:REV", state: ""
        )
    }

    // MARK: - LocalPath

    func testLocalPath() throws {
        XCTAssertEqual(try LocalPath.required("  /tmp/x  ", zh: "路径", en: "Path"), "/tmp/x")
        XCTAssertEqual(try LocalPath.required("./a:b", zh: "路径", en: "Path"), "./a:b")
        XCTAssertNil(try LocalPath.optional("   ", zh: "路径", en: "Path"))
        XCTAssertEqual(try LocalPath.optional(" /x ", zh: "路径", en: "Path"), "/x")

        for bad in ["", "   ", "https://example.com/a", "http://x", "file:foo", "C:\\x", "s3:bucket", "a:b", "/tmp/a\tb", "/tmp/a\nb"] {
            XCTAssertThrowsError(try LocalPath.required(bad, zh: "路径", en: "Path"), "expected rejection for \(bad)") { error in
                XCTAssertNotNil(error as? ServiceError)
            }
        }
        XCTAssertThrowsError(try LocalPath.optional("http://x", zh: "路径", en: "Path"))
    }

    // MARK: - PluginArgs

    func testPluginIdValidation() {
        XCTAssertEqual(PluginArgs.defaultIndexProfile, "plugin-index")
        XCTAssertEqual(PluginArgs.defaultRevocationsProfile, "plugin-revocations")
        XCTAssertEqual(PluginArgs.defaultPublisherProfile, "plugin-publisher")

        XCTAssertTrue(PluginArgs.isValidNewPluginId("my-plugin"))
        XCTAssertTrue(PluginArgs.isValidNewPluginId("a"))
        XCTAssertTrue(PluginArgs.isValidNewPluginId("plugin-1"))
        XCTAssertTrue(PluginArgs.isValidNewPluginId("1a"))
        XCTAssertTrue(PluginArgs.isValidNewPluginId(String(repeating: "a", count: 64)))
        XCTAssertFalse(PluginArgs.isValidNewPluginId(String(repeating: "a", count: 65)))
        for bad in ["", "  ", "My-Plugin", "-a", "a-", "a--b", "a_b", "a.b", "a b", "插件"] {
            XCTAssertFalse(PluginArgs.isValidNewPluginId(bad), "expected invalid new id for \(bad)")
        }

        XCTAssertTrue(PluginArgs.isValidIndexPluginId("dev.polypack.example"))
        XCTAssertTrue(PluginArgs.isValidIndexPluginId("acme.audit"))
        XCTAssertTrue(PluginArgs.isValidIndexPluginId("a." + String(repeating: "b", count: 63)))
        XCTAssertFalse(PluginArgs.isValidIndexPluginId("a." + String(repeating: "b", count: 64)))
        for bad in ["", "single", "a..b", ".a.b", "a.b.", "Acme.Audit", "a.-b", "a.b-", "a_b.c", "a.b c"] {
            XCTAssertFalse(PluginArgs.isValidIndexPluginId(bad), "expected invalid index id for \(bad)")
        }
    }

    func testNormalizeTrustRef() throws {
        XCTAssertEqual(try PluginArgs.normalizeTrustRef("env:PLUGIN_TRUST_ROOT", defaultProfile: "plugin-index", zh: "公钥", en: "Key"), "env:PLUGIN_TRUST_ROOT")
        XCTAssertEqual(try PluginArgs.normalizeTrustRef(" env : FOO_1 ", defaultProfile: "plugin-index", zh: "公钥", en: "Key"), "env:FOO_1")
        XCTAssertEqual(try PluginArgs.normalizeTrustRef("keyring", defaultProfile: "plugin-index", zh: "公钥", en: "Key"), "keyring:plugin-index")
        XCTAssertEqual(try PluginArgs.normalizeTrustRef("keyring:ops-root", defaultProfile: "plugin-index", zh: "公钥", en: "Key"), "keyring:ops-root")
        XCTAssertEqual(try PluginArgs.normalizeTrustRef("vault: ", defaultProfile: "plugin-index", zh: "公钥", en: "Key"), "vault:plugin-index")
        XCTAssertEqual(try PluginArgs.normalizeTrustRef("vault:my-vault", defaultProfile: "plugin-index", zh: "公钥", en: "Key"), "vault:my-vault")

        for bad in ["", "   ", "env:", "env:bad-name", "env:a:b", "keyring:bad name", "keyring:中文", "file:x", "plain"] {
            XCTAssertThrowsError(try PluginArgs.normalizeTrustRef(bad, defaultProfile: "plugin-index", zh: "公钥", en: "Key"), "expected rejection for \(bad)")
        }
    }

    func testValidateIndexInput() throws {
        var full = PluginArgs.IndexInput()
        full.index = " /idx.json "
        full.indexSignature = " /idx.sig "
        full.revocations = " /rev.json "
        full.revocationsSignature = " /rev.sig "
        full.trustRoot = "keyring"
        full.revocationsTrustRoot = "env:REV_ROOT"
        full.state = " /state "
        let normalized = try PluginArgs.validateIndexInput(full)
        XCTAssertEqual(normalized.index, "/idx.json")
        XCTAssertEqual(normalized.indexSignature, "/idx.sig")
        XCTAssertEqual(normalized.revocations, "/rev.json")
        XCTAssertEqual(normalized.revocationsSignature, "/rev.sig")
        XCTAssertEqual(normalized.trustRoot, "keyring:plugin-index")
        XCTAssertEqual(normalized.revocationsTrustRoot, "env:REV_ROOT")
        XCTAssertEqual(normalized.state, "/state")

        var minimal = PluginArgs.IndexInput()
        minimal.index = "/idx.json"
        minimal.trustRoot = "env:IDX_ROOT"
        minimal.revocationsTrustRoot = "env:REV_ROOT"
        let minOut = try PluginArgs.validateIndexInput(minimal)
        XCTAssertEqual(minOut.indexSignature, "")
        XCTAssertEqual(minOut.revocations, "")
        XCTAssertEqual(minOut.revocationsSignature, "")
        XCTAssertEqual(minOut.state, "")

        var equal = minimal
        equal.revocationsTrustRoot = "env:IDX_ROOT"
        XCTAssertThrowsError(try PluginArgs.validateIndexInput(equal)) { error in
            XCTAssertTrue((error as? ServiceError)?.text(lang: "en").contains("E_PLUGIN_0011") ?? false)
        }
        var equalViaDefault = minimal
        equalViaDefault.trustRoot = "keyring:plugin-revocations"
        equalViaDefault.revocationsTrustRoot = "keyring"
        XCTAssertThrowsError(try PluginArgs.validateIndexInput(equalViaDefault))

        var missingIndex = PluginArgs.IndexInput()
        missingIndex.trustRoot = "env:IDX_ROOT"
        missingIndex.revocationsTrustRoot = "env:REV_ROOT"
        XCTAssertThrowsError(try PluginArgs.validateIndexInput(missingIndex))
        var urlIndex = minimal
        urlIndex.index = "https://example.com/idx.json"
        XCTAssertThrowsError(try PluginArgs.validateIndexInput(urlIndex))
    }

    func testPluginCommandArgs() throws {
        XCTAssertEqual(try PluginArgs.newArgs(id: " my-plugin ", dir: nil, force: false), ["plugin", "new", "my-plugin"])
        XCTAssertEqual(
            try PluginArgs.newArgs(id: "my-plugin", dir: " /tmp/p ", force: true),
            ["plugin", "new", "my-plugin", "--dir", "/tmp/p", "--force"]
        )
        XCTAssertEqual(try PluginArgs.newArgs(id: "my-plugin", dir: "   ", force: false), ["plugin", "new", "my-plugin"])
        XCTAssertThrowsError(try PluginArgs.newArgs(id: "Bad", dir: nil, force: false))
        XCTAssertThrowsError(try PluginArgs.newArgs(id: "ok", dir: "http://x", force: false))

        XCTAssertEqual(try PluginArgs.checkArgs(dir: " /p "), ["plugin", "check", "/p"])
        XCTAssertThrowsError(try PluginArgs.checkArgs(dir: " "))
        XCTAssertEqual(try PluginArgs.digestArgs(wasm: "/p/a.wasm"), ["plugin", "digest", "/p/a.wasm"])
        XCTAssertThrowsError(try PluginArgs.digestArgs(wasm: "https://x/a.wasm"))

        let plain = try PluginArgs.parseSpec("dev.polypack.example")
        XCTAssertEqual(plain.id, "dev.polypack.example")
        XCTAssertNil(plain.version)
        let versioned = try PluginArgs.parseSpec(" dev.polypack.example@1.2.3-rc.1+abc ")
        XCTAssertEqual(versioned.id, "dev.polypack.example")
        XCTAssertEqual(versioned.version, "1.2.3-rc.1+abc")
        for bad in ["", "single", "dev.polypack.example@", "dev.polypack.example@1/2", "Bad.Id@1", "dev.polypack.example@" + String(repeating: "1", count: 65)] {
            XCTAssertThrowsError(try PluginArgs.parseSpec(bad), "expected parseSpec rejection for \(bad)")
        }

        XCTAssertEqual(
            try PluginArgs.addArgs(spec: "acme.audit@1.0.0", index: minimalIndex(), publisherKey: "env:PUB"),
            [
                "plugin", "add", "acme.audit@1.0.0", "--index", "/idx.json",
                "--trust-root", "keyring:plugin-index", "--revocations-trust-root", "env:REV",
                "--publisher-key", "env:PUB"
            ]
        )
        var full = minimalIndex()
        full.index = "/i"
        full.indexSignature = "/s"
        full.revocations = "/r"
        full.revocationsSignature = "/rs"
        full.state = "/st"
        XCTAssertEqual(
            try PluginArgs.addArgs(spec: "acme.audit", index: full, publisherKey: "keyring"),
            [
                "plugin", "add", "acme.audit", "--index", "/i", "--index-signature", "/s",
                "--revocations", "/r", "--revocations-signature", "/rs",
                "--trust-root", "keyring:plugin-index", "--revocations-trust-root", "env:REV",
                "--state", "/st", "--publisher-key", "keyring:plugin-publisher"
            ]
        )

        XCTAssertEqual(
            try PluginArgs.searchArgs(query: " audit ", index: minimalIndex()),
            ["plugin", "search", "audit", "--index", "/idx.json", "--trust-root", "keyring:plugin-index", "--revocations-trust-root", "env:REV"]
        )
        var badIndex = minimalIndex()
        badIndex.trustRoot = ""
        XCTAssertThrowsError(try PluginArgs.searchArgs(query: "audit", index: badIndex))
    }

    // MARK: - FarmArgs

    func testFarmDefaultsAndWorkerArgs() throws {
        XCTAssertEqual(FarmArgs.defaultFarmDir, ".polypack-farm")
        XCTAssertEqual(FarmArgs.defaultConfig, "polypack.toml")
        XCTAssertEqual(FarmArgs.defaultIdleSecs, 60)
        XCTAssertEqual(FarmArgs.defaultWaitSecs, 120)
        XCTAssertEqual(FarmArgs.defaultRetries, 1)

        XCTAssertEqual(
            try FarmArgs.workerArgs(FarmArgs.WorkerInput()),
            ["farm", "worker", "--dir", ".polypack-farm", "--jobs", "0", "--idle", "60", "--cache", "local"]
        )
        let full = FarmArgs.WorkerInput(
            dir: " /farm ", id: " w1 ", targets: [" web ", "android", "web", ""],
            jobs: "4", idleSecs: "30", cache: " s3://bucket/prefix ", workDir: " /work ",
            credentials: [
                "linux-repo-gpg=env:GPG_PASS", "linux-repo-gpg=env:GPG_PASS",
                "publish-wechat= env:POLYPACK_WECHAT_CRED "
            ]
        )
        XCTAssertEqual(try FarmArgs.workerArgs(full), [
            "farm", "worker", "--dir", "/farm", "--id", "w1",
            "--target", "web", "--target", "android",
            "--jobs", "4", "--idle", "30", "--cache", "s3://bucket/prefix", "--work-dir", "/work",
            "--credential", "linux-repo-gpg=env:GPG_PASS",
            "--credential", "publish-wechat=env:POLYPACK_WECHAT_CRED"
        ])

        let mutations: [(inout FarmArgs.WorkerInput) -> Void] = [
            { (w: inout FarmArgs.WorkerInput) in w.id = "bad id" },
            { (w: inout FarmArgs.WorkerInput) in w.id = "-x" },
            { (w: inout FarmArgs.WorkerInput) in w.id = String(repeating: "a", count: 65) },
            { (w: inout FarmArgs.WorkerInput) in w.targets = ["Bad"] },
            { (w: inout FarmArgs.WorkerInput) in w.targets = ["-x"] },
            { (w: inout FarmArgs.WorkerInput) in w.jobs = "-1" },
            { (w: inout FarmArgs.WorkerInput) in w.jobs = "abc" },
            { (w: inout FarmArgs.WorkerInput) in w.idleSecs = "1.5" },
            { (w: inout FarmArgs.WorkerInput) in w.cache = "http://x" },
            { (w: inout FarmArgs.WorkerInput) in w.cache = "s3://" },
            { (w: inout FarmArgs.WorkerInput) in w.cache = "s3://bucket?x=1" },
            { (w: inout FarmArgs.WorkerInput) in w.cache = "s3://bucket#f" },
            { (w: inout FarmArgs.WorkerInput) in w.cache = "s3://us er/x" },
            { (w: inout FarmArgs.WorkerInput) in w.cache = "s3://user@bucket/x" },
            { (w: inout FarmArgs.WorkerInput) in w.workDir = "http://x" },
            { (w: inout FarmArgs.WorkerInput) in w.credentials = [""] },
            { (w: inout FarmArgs.WorkerInput) in w.credentials = ["noeq"] },
            { (w: inout FarmArgs.WorkerInput) in w.credentials = ["linux=plainvalue"] },
            { (w: inout FarmArgs.WorkerInput) in w.credentials = ["linux=env:A=b"] },
            { (w: inout FarmArgs.WorkerInput) in w.credentials = ["linux=env:bad-var"] },
            { (w: inout FarmArgs.WorkerInput) in w.credentials = ["bad name=env:VAR"] },
            { (w: inout FarmArgs.WorkerInput) in w.credentials = ["linux=keyring:x"] }
        ]
        for mutate in mutations {
            var input = FarmArgs.WorkerInput()
            mutate(&input)
            XCTAssertThrowsError(try FarmArgs.workerArgs(input), "expected worker rejection for \(input)")
        }

        var sharedCache = FarmArgs.WorkerInput()
        sharedCache.cache = " /shared/cache "
        XCTAssertEqual(
            try FarmArgs.workerArgs(sharedCache),
            ["farm", "worker", "--dir", ".polypack-farm", "--jobs", "0", "--idle", "60", "--cache", "/shared/cache"]
        )
    }

    func testFarmSubmitArgs() throws {
        XCTAssertEqual(
            try FarmArgs.submitArgs(FarmArgs.SubmitInput()),
            [
                "farm", "submit", "--config", "polypack.toml", "--dir", ".polypack-farm",
                "--profile", "local", "--wait", "120", "--retries", "1", "--cache", "local"
            ]
        )
        let full = FarmArgs.SubmitInput(
            config: " /p/polypack.toml ", dir: " /farm ", targets: ["linux", " web "],
            profile: " ci ", waitSecs: "300", retries: "3", projectDir: " /proj ", cache: "/cache"
        )
        XCTAssertEqual(try FarmArgs.submitArgs(full), [
            "farm", "submit", "--config", "/p/polypack.toml", "--dir", "/farm",
            "--target", "linux", "--target", "web",
            "--profile", "ci", "--wait", "300", "--retries", "3",
            "--project-dir", "/proj", "--cache", "/cache"
        ])

        var badProfile = FarmArgs.SubmitInput()
        badProfile.profile = "prod"
        XCTAssertThrowsError(try FarmArgs.submitArgs(badProfile))
        var badConfig = FarmArgs.SubmitInput()
        badConfig.config = "http://x"
        XCTAssertThrowsError(try FarmArgs.submitArgs(badConfig))
        var badTarget = FarmArgs.SubmitInput()
        badTarget.targets = ["Bad"]
        XCTAssertThrowsError(try FarmArgs.submitArgs(badTarget))
        var badWait = FarmArgs.SubmitInput()
        badWait.waitSecs = "-1"
        XCTAssertThrowsError(try FarmArgs.submitArgs(badWait))
        var badRetries = FarmArgs.SubmitInput()
        badRetries.retries = "x"
        XCTAssertThrowsError(try FarmArgs.submitArgs(badRetries))
    }

    // MARK: - BridgeArgs

    func testBridgeConstantsAndGenerate() throws {
        XCTAssertEqual(BridgeArgs.languages, ["kotlin", "swift", "napi"])
        XCTAssertEqual(BridgeArgs.androidAbis, ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"])
        XCTAssertEqual(BridgeArgs.defaultAarAbis, ["arm64-v8a", "x86_64"])
        XCTAssertEqual(BridgeArgs.ohosAbis, ["arm64-v8a", "armeabi-v7a", "x86_64"])
        XCTAssertEqual(BridgeArgs.defaultOhosAbis, ["arm64-v8a"])
        XCTAssertEqual(BridgeArgs.defaultMinSdk, 24)

        XCTAssertEqual(
            try BridgeArgs.generateArgs(config: " /p/polypack.toml ", langs: ["kotlin", " swift ", "kotlin"], dryRun: true, cache: true),
            ["bridge", "generate", "--config", "/p/polypack.toml", "--lang", "kotlin", "--lang", "swift", "--cache", "--dry-run"]
        )
        XCTAssertEqual(
            try BridgeArgs.generateArgs(config: "c", langs: ["napi"], dryRun: false, cache: false),
            ["bridge", "generate", "--config", "c", "--lang", "napi"]
        )
        XCTAssertThrowsError(try BridgeArgs.generateArgs(config: "c", langs: [], dryRun: false, cache: false))
        XCTAssertThrowsError(try BridgeArgs.generateArgs(config: "c", langs: ["python"], dryRun: false, cache: false))
        XCTAssertThrowsError(try BridgeArgs.generateArgs(config: "https://x/c", langs: ["kotlin"], dryRun: false, cache: false))
    }

    func testBridgeAarOhosWasm() throws {
        XCTAssertEqual(
            try BridgeArgs.aarArgs(BridgeArgs.AarInput(config: "c")),
            ["bridge", "aar", "--config", "c", "--abi", "arm64-v8a", "--abi", "x86_64", "--min-sdk", "24", "--profile", "local"]
        )
        let full = BridgeArgs.AarInput(
            config: "/p/polypack.toml",
            abis: ["aarch64-linux-android", "x86_64", "arm64-v8a", "armeabi-v7a"],
            minSdk: "26", out: " /out ", kotlin: true, profile: " ci ", noCache: true
        )
        XCTAssertEqual(try BridgeArgs.aarArgs(full), [
            "bridge", "aar", "--config", "/p/polypack.toml",
            "--abi", "arm64-v8a", "--abi", "x86_64", "--abi", "armeabi-v7a",
            "--min-sdk", "26", "--out", "/out", "--kotlin", "--profile", "ci", "--no-cache"
        ])
        var badAbi = BridgeArgs.AarInput()
        badAbi.config = "c"
        badAbi.abis = ["mips"]
        XCTAssertThrowsError(try BridgeArgs.aarArgs(badAbi))
        var badSdk = BridgeArgs.AarInput()
        badSdk.config = "c"
        badSdk.minSdk = "0"
        XCTAssertThrowsError(try BridgeArgs.aarArgs(badSdk))
        var badSdkText = BridgeArgs.AarInput()
        badSdkText.config = "c"
        badSdkText.minSdk = "x"
        XCTAssertThrowsError(try BridgeArgs.aarArgs(badSdkText))
        var badProfile = BridgeArgs.AarInput()
        badProfile.config = "c"
        badProfile.profile = "prod"
        XCTAssertThrowsError(try BridgeArgs.aarArgs(badProfile))
        var badOut = BridgeArgs.AarInput()
        badOut.config = "c"
        badOut.out = "http://x"
        XCTAssertThrowsError(try BridgeArgs.aarArgs(badOut))
        XCTAssertThrowsError(try BridgeArgs.aarArgs(BridgeArgs.AarInput()))

        XCTAssertEqual(
            try BridgeArgs.ohosArgs(config: "c", abis: []),
            ["bridge", "ohos", "--config", "c", "--abi", "arm64-v8a"]
        )
        XCTAssertEqual(
            try BridgeArgs.ohosArgs(config: "c", abis: ["aarch64-unknown-linux-ohos", "armeabi-v7a", "arm64-v8a"]),
            ["bridge", "ohos", "--config", "c", "--abi", "arm64-v8a", "--abi", "armeabi-v7a"]
        )
        XCTAssertThrowsError(try BridgeArgs.ohosArgs(config: "c", abis: ["x86"]))
        XCTAssertThrowsError(try BridgeArgs.ohosArgs(config: "", abis: []))

        XCTAssertEqual(
            try BridgeArgs.wasmArgs(BridgeArgs.WasmInput(config: "c")),
            ["bridge", "wasm", "--config", "c", "--profile", "local"]
        )
        XCTAssertEqual(
            try BridgeArgs.wasmArgs(BridgeArgs.WasmInput(config: "/p/c", out: " /out ", profile: " ci ", noCache: true)),
            ["bridge", "wasm", "--config", "/p/c", "--out", "/out", "--profile", "ci", "--no-cache"]
        )
        XCTAssertThrowsError(try BridgeArgs.wasmArgs(BridgeArgs.WasmInput()))
        var badWasmOut = BridgeArgs.WasmInput()
        badWasmOut.config = "c"
        badWasmOut.out = "https://x/out"
        XCTAssertThrowsError(try BridgeArgs.wasmArgs(badWasmOut))
        var badWasmProfile = BridgeArgs.WasmInput()
        badWasmProfile.config = "c"
        badWasmProfile.profile = "prod"
        XCTAssertThrowsError(try BridgeArgs.wasmArgs(badWasmProfile))
    }
}
