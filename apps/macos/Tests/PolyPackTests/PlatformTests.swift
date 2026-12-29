import XCTest
@testable import PolyPack

final class PlatformTests: XCTestCase {
    private func found(_ id: String) -> ProbeFound {
        ProbeFound(id: id, path: "/usr/bin/\(id)", version: "1.0")
    }

    private func sampleCatalog() -> TargetsCatalog {
        TargetsCatalog(
            count: 5,
            headless: false,
            tier: 1,
            targets: [
                TargetInfo(
                    id: "web", tier: 1, format: "static", runtime: "browser",
                    hosts: ["macos", "linux", "win"], verify: ["http"], publish: ["static"],
                    requiredProbes: ["node", "vite"], bridge: "napi", builder: "vite", ui: ["web"]
                ),
                TargetInfo(
                    id: "android", tier: 1, format: "aab", runtime: "android",
                    hosts: ["macos", "linux", "win"], verify: ["apk"], publish: ["play"],
                    requiredProbes: ["android-sdk"], bridge: "kotlin", builder: "gradle", ui: ["native"]
                ),
                TargetInfo(id: "windows", tier: 1, format: "msi", runtime: "desktop", hosts: ["win"]),
                TargetInfo(id: "ios", tier: 1, format: "ipa", runtime: "ios", hosts: ["macos"], experimental: true),
                TargetInfo(id: "harmonyos", tier: 2, format: "hap", runtime: "ohos", hosts: ["linux", "win"])
            ]
        )
    }

    // MARK: - Platform helpers

    func testHostHelpers() {
        XCTAssertEqual(Platform.hostOS, "macos")
        XCTAssertEqual(Platform.catalogHostToken("windows"), "win")
        XCTAssertEqual(Platform.catalogHostToken("macos"), "macos")
        XCTAssertEqual(Platform.catalogHostToken("linux"), "linux")
        XCTAssertEqual(Platform.hostCapableTargets("macos"), ["macos", "web", "android", "ios"])
        XCTAssertEqual(Platform.hostCapableTargets("linux"), ["linux", "web", "android"])
        XCTAssertEqual(Platform.hostCapableTargets("windows"), ["windows", "web", "android"])

        XCTAssertEqual(Platform.recommendedTargets(hostOS: "macos", readyTargets: []), ["macos", "web"])
        XCTAssertEqual(Platform.recommendedTargets(hostOS: "macos", readyTargets: ["android"]), ["macos", "web", "android"])
        XCTAssertEqual(Platform.recommendedTargets(hostOS: "macos", readyTargets: ["ios", "android"]), ["macos", "web", "android"])
        XCTAssertEqual(Platform.recommendedTargets(hostOS: "web", readyTargets: []), ["web"])
        XCTAssertEqual(Platform.recommendedTargets(hostOS: "web", readyTargets: ["android"]), ["web", "android"])

        let catalog = sampleCatalog()
        XCTAssertEqual(
            Platform.selectableTargets(declared: ["a", "b"], catalog: catalog, hostOS: "macos"),
            ["a", "b"]
        )
        XCTAssertEqual(Platform.selectableTargets(declared: [], catalog: nil, hostOS: "macos"), [])
        XCTAssertEqual(
            Platform.selectableTargets(declared: [], catalog: catalog, hostOS: "macos"),
            ["web", "android", "ios"]
        )
        XCTAssertEqual(
            Platform.selectableTargets(declared: [], catalog: catalog, hostOS: "windows"),
            ["web", "android", "windows"]
        )
        XCTAssertEqual(
            Platform.selectableTargets(declared: [], catalog: catalog, hostOS: "linux"),
            ["web", "android"]
        )

        XCTAssertEqual(Platform.defaultChecked(selectable: ["a", "b", "c"], recommended: ["c", "x"]), ["c"])
        XCTAssertEqual(Platform.defaultChecked(selectable: ["a", "b"], recommended: []), ["a"])
        XCTAssertEqual(Platform.defaultChecked(selectable: [], recommended: ["a"]), [])
    }

    func testProbeStatusAndPriority() {
        let foundProbe = ProbeItem(id: "rust", found: found("rust"), requiredFor: [], note: nil)
        let globalMissing = ProbeItem(id: "rust", found: nil, requiredFor: [], note: nil)
        let iosMissing = ProbeItem(id: "xcode", found: nil, requiredFor: ["ios"], note: nil)
        let winMissing = ProbeItem(id: "msvc", found: nil, requiredFor: ["windows"], note: nil)

        XCTAssertEqual(Platform.probeStatus(foundProbe), .found)
        XCTAssertEqual(Platform.probeStatus(globalMissing), .missing)
        XCTAssertEqual(Platform.probeStatus(iosMissing), .missing)
        XCTAssertEqual(Platform.probeStatus(iosMissing, hostOS: "linux"), .optional)
        XCTAssertEqual(Platform.probeStatus(winMissing), .optional)
        XCTAssertEqual(Platform.probeStatus(winMissing, hostOS: "windows"), .missing)

        for id in [
            "rust", "android-sdk", "android-ndk", "harmonyos-sdk", "xcode",
            "msvc", "emsdk", "qnx-sdp", "node", "vite", "java"
        ] {
            let description = Platform.probeDescription(id)
            XCTAssertNotNil(description, "missing probe description for \(id)")
            XCTAssertFalse(description?.zh.isEmpty ?? true)
            XCTAssertFalse(description?.en.isEmpty ?? true)
            XCTAssertNotEqual(description?.zh, description?.en)
        }
        XCTAssertNil(Platform.probeDescription("unknown-probe"))

        XCTAssertEqual(Platform.probePriority("rust"), 0)
        XCTAssertEqual(Platform.probePriority("java"), 10)
        XCTAssertEqual(Platform.probePriority("unknown-probe"), 11)

        let probes = [
            ProbeItem(id: "msvc", found: nil, requiredFor: ["windows"], note: nil),
            ProbeItem(id: "custom", found: nil, requiredFor: [], note: nil),
            ProbeItem(id: "java", found: nil, requiredFor: ["android"], note: nil),
            ProbeItem(id: "xcode", found: found("xcode"), requiredFor: ["ios"], note: nil),
            ProbeItem(id: "xcode", found: nil, requiredFor: ["ios"], note: nil),
            ProbeItem(id: "aaa", found: nil, requiredFor: [], note: nil),
            ProbeItem(id: "android-sdk", found: nil, requiredFor: ["android"], note: nil),
            ProbeItem(id: "rust", found: nil, requiredFor: [], note: nil)
        ]
        XCTAssertEqual(
            Platform.missingPriority(probes: probes),
            ["rust", "android-sdk", "xcode", "java", "aaa", "custom", "msvc"]
        )
    }

    func testExtractInstallCommand() {
        XCTAssertEqual(
            Platform.extractInstallCommand("Install with `brew install xcodegen` then done"),
            "brew install xcodegen"
        )
        XCTAssertNil(Platform.extractInstallCommand("`  `"))
        XCTAssertEqual(
            Platform.extractInstallCommand("Run git clone https://github.com/x/y.git now"),
            "git clone https://github.com/x/y.git"
        )
        XCTAssertEqual(
            Platform.extractInstallCommand("运行 git clone https://github.com/x/y.git，然后配置"),
            "git clone https://github.com/x/y.git"
        )
        XCTAssertEqual(
            Platform.extractInstallCommand("clone git clone https://x/y."),
            "git clone https://x/y"
        )
        XCTAssertNil(Platform.extractInstallCommand("git clone "))
        XCTAssertNil(Platform.extractInstallCommand("no command here"))
        XCTAssertEqual(
            Platform.extractInstallCommand("`git clone https://a/b` or git clone https://c/d"),
            "git clone https://a/b"
        )
    }

    func testTargetLabelsDescriptionsAndMisc() {
        for id in [
            "web", "linux", "macos", "windows", "android", "ios",
            "harmonyos", "watchos", "wearos", "tvos", "tizen-tv"
        ] {
            let description = Platform.targetDescription(id)
            XCTAssertNotNil(description, "missing target description for \(id)")
            XCTAssertFalse(description?.zh.isEmpty ?? true)
            XCTAssertFalse(description?.en.isEmpty ?? true)
        }
        XCTAssertNil(Platform.targetDescription("unknown-target"))
        XCTAssertEqual(Platform.targetLabel("web"), "Web")
        XCTAssertEqual(Platform.targetLabel("macos"), "macOS")
        XCTAssertEqual(Platform.targetLabel("wearos"), "Wear OS")
        XCTAssertEqual(Platform.targetLabel("tizen-tv"), "tizen-tv")
        XCTAssertEqual(Platform.artifactsDir(URL(fileURLWithPath: "/p")).path, "/p/.polypack/packages")
        XCTAssertEqual(Platform.expandTildePath("/abs/path"), "/abs/path")
        XCTAssertFalse(Platform.formatBytes(18_400_000).isEmpty)
        XCTAssertFalse(Platform.formatBytes(0).isEmpty)
        XCTAssertFalse(Platform.formatBytes(UInt64.max).isEmpty)
    }

    // MARK: - TargetsCatalog

    func testTargetsCatalogParsingAndArgs() throws {
        let header = #"{"event":"targets","count":2,"headless":true,"tier":1}"#
        let row = #"{"event":"target","id":"web","tier":1,"format":"static","runtime":"browser","hosts":["macos","linux"],"verify":["http"],"publish":["static"],"required_probes":["node","vite"],"bridge":"napi","builder":"vite","experimental":true,"ui":["web"]}"#
        let catalog = try XCTUnwrap(TargetsCatalog.parseStdout(header + "\n" + row))
        XCTAssertEqual(catalog.count, 2)
        XCTAssertEqual(catalog.headless, true)
        XCTAssertEqual(catalog.tier, 1)
        XCTAssertEqual(catalog.targets.count, 1)
        let info = try XCTUnwrap(catalog.targets.first)
        XCTAssertEqual(info.id, "web")
        XCTAssertEqual(info.format, "static")
        XCTAssertEqual(info.hosts, ["macos", "linux"])
        XCTAssertEqual(info.verify, ["http"])
        XCTAssertEqual(info.publish, ["static"])
        XCTAssertEqual(info.requiredProbes, ["node", "vite"])
        XCTAssertEqual(info.bridge, "napi")
        XCTAssertEqual(info.builder, "vite")
        XCTAssertEqual(info.experimental, true)
        XCTAssertEqual(info.ui, ["web"])

        let roundTrip = try XCTUnwrap(JSONValue(string: info.jsonValue.encoded(pretty: true)))
        XCTAssertEqual(TargetInfo.parse(roundTrip), info)

        let noHeader = try XCTUnwrap(TargetsCatalog.parseStdout(row))
        XCTAssertEqual(noHeader.count, 1)
        XCTAssertEqual(noHeader.tier, nil)
        XCTAssertNil(TargetsCatalog.parseStdout("not json"))
        XCTAssertNil(TargetsCatalog.parseStdout(""))

        XCTAssertEqual(TargetsCatalog.args(), ["targets"])
        XCTAssertEqual(TargetsCatalog.args(tier: 1, headless: true), ["targets", "--tier", "1", "--headless"])
        XCTAssertEqual(TargetsCatalog.args(tier: 0, headless: false), ["targets", "--tier", "0"])

        XCTAssertEqual(
            TargetInfo(id: "linux", format: "appimage").supportedFormats,
            ["appimage", "deb", "rpm", "flatpak", "snap"]
        )
        XCTAssertEqual(TargetInfo(id: "windows").supportedFormats, ["msi", "nsis"])
        XCTAssertEqual(TargetInfo(id: "web", format: "static").supportedFormats, ["static"])
        XCTAssertEqual(TargetInfo(id: "web").supportedFormats, [])
    }

    // MARK: - TargetQueries

    func testTargetMissingProbesAndReadiness() {
        let doctor = DoctorReport(
            probes: [
                ProbeItem(id: "node", found: nil, requiredFor: ["web"], note: nil),
                ProbeItem(id: "vite", found: found("vite"), requiredFor: ["web"], note: nil),
                ProbeItem(id: "rust", found: nil, requiredFor: ["android"], note: nil),
                ProbeItem(id: "ios-probe", found: found("ios-probe"), requiredFor: ["ios"], note: nil)
            ],
            targets: [
                TargetGap(id: "web", missing: ["node"], ready: false, source: nil),
                TargetGap(id: "ready-gap", missing: [], ready: true, source: nil),
                TargetGap(id: "stalled", missing: [], ready: false, source: nil)
            ]
        )
        XCTAssertEqual(TargetQueries.targetMissingProbes(id: "web", doctor: doctor), ["node"])
        XCTAssertEqual(TargetQueries.targetMissingProbes(id: "android", doctor: doctor), ["rust"])
        XCTAssertEqual(TargetQueries.targetMissingProbes(id: "ios", doctor: doctor), [])
        XCTAssertNil(TargetQueries.targetMissingProbes(id: "unknown", doctor: doctor))

        let web = TargetInfo(id: "web", requiredProbes: ["node"])
        let android = TargetInfo(id: "android")
        let ios = TargetInfo(id: "ios")
        let readyGap = TargetInfo(id: "ready-gap")
        let stalledWithProbe = TargetInfo(id: "stalled", requiredProbes: ["android-sdk"])
        let stalledWithoutProbe = TargetInfo(id: "stalled")
        let unknown = TargetInfo(id: "unknown")

        XCTAssertEqual(TargetQueries.targetReadiness(web, doctor: nil), .unknown)
        XCTAssertEqual(TargetQueries.targetReadiness(web, doctor: doctor), .notReady(["node"]))
        XCTAssertEqual(TargetQueries.targetReadiness(android, doctor: doctor), .notReady(["rust"]))
        XCTAssertEqual(TargetQueries.targetReadiness(ios, doctor: doctor), .ready)
        XCTAssertEqual(TargetQueries.targetReadiness(readyGap, doctor: doctor), .ready)
        XCTAssertEqual(TargetQueries.targetReadiness(stalledWithProbe, doctor: doctor), .unknown)
        XCTAssertEqual(TargetQueries.targetReadiness(stalledWithoutProbe, doctor: doctor), .notReady([]))
        XCTAssertEqual(TargetQueries.targetReadiness(unknown, doctor: doctor), .unknown)

        XCTAssertEqual(TargetReadiness.notReady(["a", "b"]).missing, ["a", "b"])
        XCTAssertEqual(TargetReadiness.ready.missing, [])
        XCTAssertEqual(TargetReadiness.unknown.missing, [])
    }

    func testMatchesFilters() {
        let android = TargetInfo(
            id: "android", tier: 1, format: "aab", runtime: "android",
            hosts: ["macos", "linux"], verify: ["apk"], publish: ["play"],
            requiredProbes: ["android-sdk"], bridge: "kotlin", builder: "gradle",
            experimental: false, ui: ["native"]
        )
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: TargetFilters(), readiness: .unknown, isPlugin: false, hostToken: "macos"))

        var filters = TargetFilters()
        filters.tier = 2
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        filters.tier = 1
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))

        filters = TargetFilters()
        filters.hostCompatibleOnly = true
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "win"))

        filters = TargetFilters()
        filters.hasVerify = true
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        XCTAssertFalse(TargetQueries.matchesFilters(TargetInfo(id: "x"), filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))

        filters = TargetFilters()
        filters.hasPublish = true
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        XCTAssertFalse(TargetQueries.matchesFilters(TargetInfo(id: "x"), filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))

        filters = TargetFilters()
        filters.experimentalOnly = true
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: true, hostToken: "macos"))
        XCTAssertTrue(TargetQueries.matchesFilters(TargetInfo(id: "x", experimental: true), filters: filters, readiness: .ready, isPlugin: true, hostToken: "macos"))

        filters = TargetFilters()
        filters.pluginOnly = true
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: true, hostToken: "macos"))

        filters = TargetFilters()
        filters.readiness = .ready
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .notReady(["x"]), isPlugin: false, hostToken: "macos"))
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .unknown, isPlugin: false, hostToken: "macos"))
        filters.readiness = .notReady
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .notReady(["x"]), isPlugin: false, hostToken: "macos"))
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .unknown, isPlugin: false, hostToken: "macos"))
        filters.readiness = .any
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .unknown, isPlugin: false, hostToken: "macos"))

        filters = TargetFilters()
        filters.search = "ANDROID gradle"
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        filters.search = "kotlin play android-sdk"
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        filters.search = "  macos  "
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        filters.search = "windows"
        XCTAssertFalse(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
        filters.search = "   "
        XCTAssertTrue(TargetQueries.matchesFilters(android, filters: filters, readiness: .ready, isPlugin: false, hostToken: "macos"))
    }

    func testTargetChoicesAndBrowser() throws {
        let catalog = sampleCatalog()
        let doctor = DoctorReport(
            probes: [],
            targets: [TargetGap(id: "android", missing: ["android-sdk"], ready: false, source: nil)]
        )

        let declared = TargetQueries.targetChoices(
            declared: ["web", "android", "plugin-x"],
            catalog: catalog,
            doctor: doctor,
            pluginIds: ["plugin-x"],
            hostOS: "macos"
        )
        XCTAssertEqual(declared.map { $0.id }, ["web", "android", "plugin-x"])
        let web = declared[0]
        XCTAssertEqual(web.format, "static")
        XCTAssertEqual(web.supportedFormats, ["static"])
        XCTAssertEqual(web.hosts, ["macos", "linux", "win"])
        XCTAssertTrue(web.available)
        XCTAssertNil(web.reason)
        XCTAssertTrue(web.recommended)
        XCTAssertFalse(web.plugin)
        let android = declared[1]
        XCTAssertEqual(android.format, "aab")
        XCTAssertFalse(android.available)
        XCTAssertEqual(android.reason, .missingProbes(["android-sdk"]))
        XCTAssertFalse(android.recommended)
        XCTAssertFalse(android.plugin)
        let plugin = declared[2]
        XCTAssertTrue(plugin.plugin)
        XCTAssertTrue(plugin.available)
        XCTAssertNil(plugin.reason)
        XCTAssertEqual(plugin.format, "")
        XCTAssertEqual(plugin.supportedFormats, [])

        let catalogMac = TargetQueries.targetChoices(
            declared: [], catalog: catalog, doctor: doctor, pluginIds: [], hostOS: "macos"
        )
        XCTAssertEqual(catalogMac.map { $0.id }, ["web", "android", "ios"])
        let catalogWin = TargetQueries.targetChoices(
            declared: [], catalog: catalog, doctor: doctor, pluginIds: [], hostOS: "windows"
        )
        XCTAssertEqual(catalogWin.map { $0.id }, ["web", "android", "windows"])
        XCTAssertTrue(catalogWin[0].available)
        XCTAssertFalse(catalogWin[1].available)
        XCTAssertTrue(catalogWin[2].available)

        let wrongHost = TargetQueries.targetChoices(
            declared: ["windows"], catalog: catalog, doctor: doctor, pluginIds: [], hostOS: "macos"
        )
        XCTAssertEqual(wrongHost.count, 1)
        XCTAssertFalse(wrongHost[0].available)
        XCTAssertEqual(wrongHost[0].reason, .host(["win"]))

        let gapPlugin = TargetQueries.targetChoices(
            declared: ["declared-plugin"],
            catalog: catalog,
            doctor: DoctorReport(probes: [], targets: [TargetGap(id: "declared-plugin", missing: [], ready: true, source: "plugin")]),
            pluginIds: [],
            hostOS: "macos"
        )
        XCTAssertEqual(gapPlugin.count, 1)
        XCTAssertTrue(gapPlugin[0].plugin)
        XCTAssertTrue(gapPlugin[0].available)

        let choices = [
            TargetChoice(id: "a", format: "", supportedFormats: [], hosts: [], available: true, reason: nil, recommended: false, plugin: false),
            TargetChoice(id: "b", format: "", supportedFormats: [], hosts: [], available: false, reason: .missingProbes(["p"]), recommended: false, plugin: false)
        ]
        XCTAssertEqual(TargetQueries.defaultSelected(choices: choices, fromDeclared: true), ["a"])
        XCTAssertEqual(TargetQueries.defaultSelected(choices: choices, fromDeclared: false), ["a"])
        let unavailable = [choices[1]]
        XCTAssertEqual(TargetQueries.defaultSelected(choices: unavailable, fromDeclared: true), [])
        XCTAssertEqual(TargetQueries.defaultSelected(choices: unavailable, fromDeclared: false), ["b"])
        XCTAssertEqual(TargetQueries.defaultSelected(choices: [], fromDeclared: false), [])
        XCTAssertEqual(TargetQueries.applyPendingSelection(ids: ["a", "b", "c"], pending: ["c", "a", "x"]), ["a", "c"])
        XCTAssertEqual(TargetQueries.targetDefaultFormat(id: "web", catalog: catalog), "static")
        XCTAssertEqual(TargetQueries.targetDefaultFormat(id: "missing", catalog: catalog), "")
        XCTAssertEqual(TargetQueries.targetDefaultFormat(id: "web", catalog: nil), "")

        let copiedPlugin = try XCTUnwrap(JSONValue(string: TargetQueries.copiedTargetJson(TargetInfo(id: "plug"), isPlugin: true)))
        XCTAssertEqual(copiedPlugin["source"]?.stringValue, "plugin")
        XCTAssertEqual(copiedPlugin["id"]?.stringValue, "plug")
        let copiedBuiltin = try XCTUnwrap(JSONValue(string: TargetQueries.copiedTargetJson(webInfo(), isPlugin: false)))
        XCTAssertEqual(copiedBuiltin["id"]?.stringValue, "web")
        XCTAssertEqual(copiedBuiltin["tier"]?.intValue, 1)
        XCTAssertEqual(TargetQueries.pluginTargetInfo("my-plugin"), TargetInfo(id: "my-plugin"))

        let browser = TargetQueries.browserTargets(
            catalog: catalog,
            doctor: DoctorReport(
                probes: [ProbeItem(id: "android-sdk", found: nil, requiredFor: ["android"], note: nil)],
                targets: [TargetGap(id: "plug-a", missing: [], ready: false, source: "plugin")]
            ),
            configPluginIds: ["plug-b", "web"]
        )
        XCTAssertEqual(browser.map { $0.target.id }, ["web", "android", "windows", "ios", "harmonyos", "plug-b", "plug-a"])
        XCTAssertTrue(browser[0].plugin) // "web" is in configPluginIds
        XCTAssertFalse(browser[1].plugin)
        XCTAssertEqual(browser[1].readiness, .notReady(["android-sdk"]))
        XCTAssertEqual(browser[2].readiness, .unknown)
        XCTAssertTrue(browser[5].plugin)
        XCTAssertEqual(browser[5].target, TargetInfo(id: "plug-b"))
        XCTAssertTrue(browser[6].plugin)
        XCTAssertEqual(browser[6].readiness, .notReady([]))
    }

    private func webInfo() -> TargetInfo {
        TargetInfo(id: "web", tier: 1, format: "static", runtime: "browser", hosts: ["macos"])
    }

    func testHostCompatible() {
        let target = TargetInfo(id: "web", hosts: ["macos"])
        XCTAssertTrue(TargetQueries.hostCompatible(target, token: "macos"))
        XCTAssertFalse(TargetQueries.hostCompatible(target, token: "win"))
    }
}
