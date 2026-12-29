import XCTest
@testable import PolyPack

final class ParserTests: XCTestCase {
    // MARK: - ErrorCodes

    func testErrorCodeClassification() {
        XCTAssertEqual(ErrorCodes.prefixOf(code: "polypack::E_CFG_0002"), "E_CFG")
        XCTAssertEqual(ErrorCodes.prefixOf(code: "E_CFG_0002"), "E_CFG")
        XCTAssertNil(ErrorCodes.prefixOf(code: "polypack::E_CFG_12"))
        XCTAssertNil(ErrorCodes.prefixOf(code: "polypack::E_CFG_00021"))
        XCTAssertNil(ErrorCodes.prefixOf(code: "polypack::E_0001"))
        XCTAssertNil(ErrorCodes.prefixOf(code: "garbage"))

        XCTAssertTrue(ErrorCodes.isStableCode("polypack::E_COMPILE_0001"))
        XCTAssertTrue(ErrorCodes.isStableCode("polypack::E_V2_0000"))
        XCTAssertFalse(ErrorCodes.isStableCode("polypack::e_cfg_0001"))
        XCTAssertFalse(ErrorCodes.isStableCode("E_CFG_0001"))
        XCTAssertFalse(ErrorCodes.isStableCode("polypack::E_CFG_001"))
        XCTAssertFalse(ErrorCodes.isStableCode("polypack::E_CFG_00001"))
        XCTAssertFalse(ErrorCodes.isStableCode("polypack::E_0001"))
        XCTAssertFalse(ErrorCodes.isStableCode("polypack::E__0001"))
    }

    func testStderrDiagnosticParsingLastLineWins() {
        let stderr = """
        some log line
        [warn] not a diagnostic
        [polypack::E_COMPILE_0001] first message
          [polypack::E_SIGN_0002] second message
        [other] noise
        """
        let diag = ErrorCodes.parseStderrDiagnostic(stderr)
        XCTAssertEqual(diag, StderrDiagnostic(code: "polypack::E_SIGN_0002", message: "second message"))
        XCTAssertNil(ErrorCodes.parseStderrDiagnostic("no diagnostics here"))
        XCTAssertNil(ErrorCodes.parseStderrDiagnostic("[polypack::E_CFG_001] short code"))
        XCTAssertNil(ErrorCodes.parseStderrDiagnostic("[polypack::E_CFG_0001]no space"))
        let single = ErrorCodes.parseStderrDiagnostic("[polypack::E_CFG_0001] bad config")
        XCTAssertEqual(single?.code, "polypack::E_CFG_0001")
        XCTAssertEqual(single?.message, "bad config")
    }

    func testSharedErrorCodesLookup() {
        let codes = ErrorCodes.load()
        XCTAssertGreaterThan(codes.codeCount, 50)
        XCTAssertGreaterThan(codes.prefixCount, 10)
        XCTAssertFalse(codes.actionVocabulary.isEmpty)

        let zh = codes.describe(code: "polypack::E_COMPILE_0001", lang: "zh")
        let en = codes.describe(code: "polypack::E_COMPILE_0001", lang: "en")
        XCTAssertEqual(zh?.title, "核心 crate 编译失败")
        XCTAssertEqual(en?.title, "Core crate compilation failed")
        XCTAssertEqual(zh?.action, "retry")
        XCTAssertTrue(codes.knows(code: "polypack::E_COMPILE_0001"))
        XCTAssertFalse(codes.knows(code: "polypack::E_ZZZ_0001"))
        XCTAssertNil(codes.describe(code: "polypack::E_ZZZ_0001", lang: "en"))
        XCTAssertNil(codes.describe(code: "not-a-code", lang: "en"))
    }

    func testPrefixFallbackWithCustomTable() {
        let codes = ErrorCodes(
            prefixes: ["E_XYZ": ErrorCodes.Entry(zh: "模块错误", en: "Module error", action: "fix_project")],
            codes: ["polypack::E_XYZ_0001": ErrorCodes.Entry(zh: "精确标题", en: "Exact title", action: "retry")],
            actionVocabulary: ["retry"]
        )
        XCTAssertEqual(codes.describe(code: "polypack::E_XYZ_0001", lang: "zh")?.title, "精确标题")
        XCTAssertEqual(codes.describe(code: "polypack::E_XYZ_0001", lang: "en")?.action, "retry")
        XCTAssertEqual(codes.describe(code: "polypack::E_XYZ_0002", lang: "en")?.title, "Module error")
        XCTAssertEqual(codes.describe(code: "polypack::E_XYZ_0002", lang: "zh")?.action, "fix_project")
        XCTAssertNil(codes.describe(code: "polypack::E_ABC_0001", lang: "en"))
        XCTAssertTrue(codes.knows(code: "polypack::E_XYZ_0002"))
        XCTAssertFalse(codes.knows(code: "polypack::E_ABC_0001"))
    }

    // MARK: - DoctorReport

    func testDoctorReportParsing() throws {
        let stdout = """
        {"event":"doctor","summary":{"found":2,"missing":1,"probes":3,"targets_ready":1},"host":{"triple":"x86_64-apple-darwin","os":"macos","arch":"x86_64"},"targets":[{"id":"web","missing":[],"ready":true,"source":"builtin"},{"id":"android","missing":["android-sdk"],"ready":false,"source":"builtin"},{"id":"acme.t","missing":["plugin-probe"],"ready":false,"source":"plugin"}]}
        not json
        {"event":"probe","id":"rust","found":{"id":"rust","path":"/usr/bin/rustc","version":"1.80.0"},"required_for":["web","android"]}
        {"event":"probe","id":"android-sdk","found":null,"required_for":["android"],"note":"`brew install android-sdk`"}
        {"id":"emsdk","found":{"id":"emsdk","path":"/opt/emsdk","version":"3.1"},"required_for":["web"],"note":null}
        {"event":"probe","id":"broken","found":"oops","required_for":[]}
        {"event":"other","id":"ignored"}
        """
        let report = try XCTUnwrap(DoctorReport.parseStdout(stdout))
        XCTAssertEqual(report.summary, DoctorSummary(found: 2, missing: 1, probes: 3, targetsReady: 1))
        XCTAssertEqual(report.host, DoctorHost(triple: "x86_64-apple-darwin", os: "macos", arch: "x86_64"))
        XCTAssertEqual(report.targets.count, 3)
        XCTAssertEqual(report.targets[0], TargetGap(id: "web", missing: [], ready: true, source: "builtin"))
        XCTAssertEqual(report.targets[1], TargetGap(id: "android", missing: ["android-sdk"], ready: false, source: "builtin"))
        XCTAssertEqual(report.targets[2].source, "plugin")
        XCTAssertEqual(report.probes.count, 3)
        XCTAssertEqual(report.missingCount, 1)
        XCTAssertEqual(report.probes[0].id, "rust")
        XCTAssertEqual(report.probes[0].found?.path, "/usr/bin/rustc")
        XCTAssertEqual(report.probes[0].found?.version, "1.80.0")
        XCTAssertEqual(report.probes[0].requiredFor, ["web", "android"])
        XCTAssertNil(report.probes[1].found)
        XCTAssertEqual(report.probes[1].requiredFor, ["android"])
        XCTAssertEqual(report.probes[1].note, "`brew install android-sdk`")
        XCTAssertEqual(report.probes[2].id, "emsdk")
        XCTAssertEqual(report.probes[2].found?.version, "3.1")
    }

    func testDoctorReportEdgeCases() {
        XCTAssertNil(DoctorReport.fromEvents([]))
        XCTAssertNil(DoctorReport.parseStdout("junk\nmore junk"))

        let legacyOnly = DoctorReport.fromEvents([
            JSONValue(any: ["id": "node", "found": NSNull(), "required_for": ["web"]])
        ])
        XCTAssertNotNil(legacyOnly)
        XCTAssertEqual(legacyOnly?.probes.count, 1)
        XCTAssertEqual(legacyOnly?.probes.first?.found, nil)
        XCTAssertEqual(legacyOnly?.summary.found, 0)
        XCTAssertEqual(legacyOnly?.missingCount, 1)

        let headerOnly = DoctorReport.fromEvents([
            JSONValue(any: ["event": "doctor", "summary": ["found": 0, "missing": 0]])
        ])
        XCTAssertEqual(headerOnly?.summary, DoctorSummary(found: 0, missing: 0, probes: 0, targetsReady: 0))
        XCTAssertNil(headerOnly?.host)

        XCTAssertEqual(DoctorReport.args(config: "/p/polypack.toml"), ["doctor", "--config", "/p/polypack.toml"])
        XCTAssertEqual(DoctorReport.args(config: nil), ["doctor"])
    }

    // MARK: - TargetsCatalog parsing

    func testTargetsCatalogParsing() throws {
        let stdout = """
        {"event":"targets","count":2,"headless":true,"tier":1}
        not json
        {"event":"target","id":"web","tier":1,"format":"site","runtime":"ts","hosts":["linux","macos","win"],"verify":["sbom"],"publish":["wechat"],"required_probes":["node"],"experimental":false,"ui":["react"]}
        {"event":"target","id":"android","tier":1,"format":"aab","builder":"gradle","bridge":"uniffi"}
        """
        let catalog = try XCTUnwrap(TargetsCatalog.parseStdout(stdout))
        XCTAssertEqual(catalog.count, 2)
        XCTAssertTrue(catalog.headless)
        XCTAssertEqual(catalog.tier, 1)
        XCTAssertEqual(catalog.targets.count, 2)
        let web = catalog.targets[0]
        XCTAssertEqual(web.id, "web")
        XCTAssertEqual(web.format, "site")
        XCTAssertEqual(web.runtime, "ts")
        XCTAssertEqual(web.hosts, ["linux", "macos", "win"])
        XCTAssertEqual(web.verify, ["sbom"])
        XCTAssertEqual(web.publish, ["wechat"])
        XCTAssertEqual(web.requiredProbes, ["node"])
        XCTAssertEqual(web.ui, ["react"])
        XCTAssertNil(web.bridge)
        XCTAssertEqual(web.supportedFormats, ["site"])
        let android = catalog.targets[1]
        XCTAssertEqual(android.builder, "gradle")
        XCTAssertEqual(android.bridge, "uniffi")
        XCTAssertEqual(android.supportedFormats, ["aab"])

        XCTAssertEqual(TargetsCatalog.args(), ["targets"])
        XCTAssertEqual(TargetsCatalog.args(tier: 1, headless: true), ["targets", "--tier", "1", "--headless"])
        XCTAssertNil(TargetsCatalog.fromEvents([]))
        XCTAssertNil(TargetsCatalog.parseStdout("garbage"))
    }

    func testTargetsCatalogHeaderlessAndTargetJSON() throws {
        let rows = TargetsCatalog.fromEvents([
            JSONValue(any: ["event": "target", "id": "linux", "tier": 1, "format": "appimage"]),
            JSONValue(any: ["event": "target", "id": "web"])
        ])
        XCTAssertEqual(rows?.count, 2)
        XCTAssertEqual(rows?.targets.map { $0.id }, ["linux", "web"])
        XCTAssertEqual(Array(rows?.targets[0].supportedFormats.prefix(2) ?? []), ["appimage", "deb"])

        let linux = try XCTUnwrap(rows?.targets[0])
        let pluginCopy = try XCTUnwrap(JSONValue(string: TargetQueries.copiedTargetJson(linux, isPlugin: true)))
        XCTAssertEqual(pluginCopy, JSONValue(any: ["id": "linux", "source": "plugin"]))
        let builtinCopy = try XCTUnwrap(JSONValue(string: TargetQueries.copiedTargetJson(linux, isPlugin: false)))
        XCTAssertEqual(builtinCopy["id"]?.stringValue, "linux")
        XCTAssertEqual(builtinCopy["tier"]?.intValue, 1)
        XCTAssertEqual(builtinCopy["format"]?.stringValue, "appimage")
        XCTAssertEqual(builtinCopy["hosts"]?.arrayValue?.isEmpty, true)
    }
}
