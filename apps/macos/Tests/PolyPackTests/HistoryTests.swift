import XCTest
@testable import PolyPack

final class HistoryTests: XCTestCase {
    private func makeRecord(
        buildId: String = "b1",
        ts: UInt64 = 1000,
        target: String = "web",
        event: String = "packaged",
        status: String = "success",
        durationMs: UInt64 = 500,
        artifact: String? = nil,
        digest: String? = nil,
        errorCode: String? = nil
    ) -> HistoryRecord {
        var dict: [String: Any] = [
            "schema_version": 1,
            "build_id": buildId,
            "ts": Int(ts),
            "target": target,
            "event": event,
            "status": status,
            "duration_ms": Int(durationMs)
        ]
        if let artifact = artifact { dict["artifact"] = artifact }
        if let digest = digest { dict["artifact_digest"] = digest }
        if let errorCode = errorCode { dict["error_code"] = errorCode }
        guard let record = HistoryRecord(json: JSONValue(any: dict)) else {
            fatalError("test record JSON must stay valid")
        }
        return record
    }

    private func writeFile(_ text: String, to path: String) throws {
        let url = URL(fileURLWithPath: path)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    private func writeHistory(root: URL, lines: [String]) throws {
        let url = HistoryService.historyPath(root)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data((lines.joined(separator: "\n") + "\n").utf8).write(to: url)
    }

    private func makeBase(_ name: String) -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-hist-\(name)-\(UUID().uuidString)", isDirectory: true)
    }

    // MARK: - Parsing & loading

    func testHistoryRecordParsing() {
        let json = JSONValue(any: [
            "schema_version": 1, "build_id": "b1", "ts": 1_700_000_000_000, "target": "web",
            "event": "packaged", "status": "success", "duration_ms": 1234,
            "artifact": "/work/demo/out/app.zip", "artifact_digest": "sha256:abc", "error_code": "polypack::E_X_0001"
        ])
        let record = HistoryRecord(json: json)
        XCTAssertEqual(record?.schemaVersion, 1)
        XCTAssertEqual(record?.buildId, "b1")
        XCTAssertEqual(record?.ts, 1_700_000_000_000)
        XCTAssertEqual(record?.target, "web")
        XCTAssertEqual(record?.event, "packaged")
        XCTAssertEqual(record?.status, "success")
        XCTAssertEqual(record?.durationMs, 1234)
        XCTAssertEqual(record?.artifact, "/work/demo/out/app.zip")
        XCTAssertEqual(record?.artifactDigest, "sha256:abc")
        XCTAssertEqual(record?.errorCode, "polypack::E_X_0001")

        XCTAssertNil(HistoryRecord(json: JSONValue(any: [
            "schema_version": 1, "build_id": "b", "ts": 1, "target": "web", "event": "x", "status": "success"
        ])))
        XCTAssertNil(HistoryRecord(json: JSONValue(any: [
            "schema_version": 1, "build_id": "b", "ts": 1, "target": "web", "event": "x", "status": "success", "duration_ms": "nope"
        ])))
        let minimal = HistoryRecord(json: JSONValue(any: [
            "schema_version": 1, "build_id": "b", "ts": 1, "target": "web", "event": "x", "status": "success", "duration_ms": 0
        ]))
        XCTAssertNotNil(minimal)
        XCTAssertNil(minimal?.artifact)
        XCTAssertNil(minimal?.artifactDigest)
        XCTAssertNil(minimal?.errorCode)
    }

    func testLoadHistoryFileMissingCorruptAndRedacted() throws {
        let base = makeBase("load")
        defer { try? FileManager.default.removeItem(at: base) }
        let root = base.appendingPathComponent("root", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)

        XCTAssertEqual(HistoryService.historyPath(root).path, root.appendingPathComponent(".polypack/history/events.jsonl").path)
        let missing = try HistoryService.loadHistoryFile(root: root)
        XCTAssertEqual(missing, HistoryRead())
        XCTAssertEqual(HistoryService.readHistory(root: root), HistoryRead())

        let canon = root.resolvingSymlinksInPath().standardizedFileURL.path
        let lines = [
            "{\"schema_version\":1,\"build_id\":\"b1\",\"ts\":1000,\"target\":\"web\",\"event\":\"built\",\"status\":\"success\",\"duration_ms\":500,\"artifact\":\"\(canon)/out/app.zip\"}",
            "{\"schema_version\":1,\"build_id\":\"b2\",\"ts\":2000,\"target\":\"web\",\"event\":\"built\",\"status\":\"success\",\"duration_ms\":600,\"artifact\":\"/outside/secret.txt\"}",
            "not json",
            "",
            "{\"schema_version\":1,\"build_id\":\"b3\",\"ts\":3000,\"target\":\"android\",\"event\":\"built\",\"status\":\"failed\",\"duration_ms\":700,\"error_code\":\"polypack::E_TGT_0001\"}",
            "{\"schema_version\":1,\"build_id\":\"b4\",\"ts\":3500,\"target\":\"linux\",\"event\":\"built\",\"status\":\"success\",\"duration_ms\":800,\"artifact\":\"../escape.zip\"}",
            "{\"schema_version\":1}",
            "{\"schema_version\":1,\"build_id\":\"b5\",\"ts\":4000,\"target\":\"web\",\"event\":\"built\",\"status\":\"warning\",\"duration_ms\":900,\"artifact\":\"dist/site\",\"artifact_digest\":\"sha256:dead\"}"
        ]
        try writeHistory(root: root, lines: lines)
        let read = try HistoryService.loadHistoryFile(root: root)
        XCTAssertEqual(read.skipped, 2)
        XCTAssertEqual(read.records.count, 5)
        XCTAssertEqual(read.records[0].buildId, "b1")
        XCTAssertEqual(read.records[0].artifact, "out/app.zip")
        XCTAssertEqual(read.records[0].durationMs, 500)
        XCTAssertEqual(read.records[1].artifact, HistoryService.redactedPath)
        XCTAssertEqual(read.records[2].target, "android")
        XCTAssertEqual(read.records[2].status, "failed")
        XCTAssertEqual(read.records[2].errorCode, "polypack::E_TGT_0001")
        XCTAssertNil(read.records[2].artifact)
        XCTAssertEqual(read.records[3].artifact, HistoryService.redactedPath)
        XCTAssertEqual(read.records[4].artifact, "dist/site")
        XCTAssertEqual(read.records[4].artifactDigest, "sha256:dead")
        XCTAssertEqual(read.records[4].status, "warning")
        XCTAssertEqual(HistoryService.readHistory(root: root), read)
    }

    // MARK: - Artifact redaction & resolution

    func testRedactAndResolveArtifact() throws {
        let base = makeBase("artifact")
        defer { try? FileManager.default.removeItem(at: base) }
        let root = base.appendingPathComponent("root", isDirectory: true)
        let outside = base.appendingPathComponent("outside", isDirectory: true)
        let fm = FileManager.default
        try fm.createDirectory(at: root.appendingPathComponent("out"), withIntermediateDirectories: true)
        try fm.createDirectory(at: outside, withIntermediateDirectories: true)
        try Data("zip".utf8).write(to: root.appendingPathComponent("out/app.zip"))
        try Data("secret".utf8).write(to: outside.appendingPathComponent("secret.zip"))
        try fm.createSymbolicLink(at: root.appendingPathComponent("link"), withDestinationURL: outside)
        try fm.createSymbolicLink(at: root.appendingPathComponent("linkin"), withDestinationURL: root.appendingPathComponent("out"))
        let canon = root.resolvingSymlinksInPath().standardizedFileURL.path

        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: canon + "/out/app.zip"), "out/app.zip")
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: canon + "/out/missing.zip"), "out/missing.zip")
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: canon), ".")
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: canon + "/../outside/secret.zip"), HistoryService.redactedPath)
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: "/outside/secret.txt"), HistoryService.redactedPath)
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: canon + "/link/secret.zip"), HistoryService.redactedPath)
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: "out\\app.zip"), "out/app.zip")
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: "a/../b"), HistoryService.redactedPath)
        XCTAssertEqual(HistoryService.redactArtifact(root: root, artifact: "dist/app.zip"), "dist/app.zip")

        XCTAssertTrue(HistoryService.resolveArtifact(root: root, artifact: "out/app.zip")?.path.hasSuffix("/out/app.zip") ?? false)
        XCTAssertTrue(HistoryService.resolveArtifact(root: root, artifact: " out/app.zip ")?.path.hasSuffix("/out/app.zip") ?? false)
        XCTAssertTrue(HistoryService.resolveArtifact(root: root, artifact: "out/missing.zip")?.path.hasSuffix("/out/missing.zip") ?? false)
        XCTAssertTrue(HistoryService.resolveArtifact(root: root, artifact: "vendor/missing.zip")?.path.hasSuffix("/vendor/missing.zip") ?? false)
        XCTAssertTrue(HistoryService.resolveArtifact(root: root, artifact: "linkin/app.zip")?.path.hasSuffix("/linkin/app.zip") ?? false)
        XCTAssertNil(HistoryService.resolveArtifact(root: root, artifact: HistoryService.redactedPath))
        XCTAssertNil(HistoryService.resolveArtifact(root: root, artifact: ""))
        XCTAssertNil(HistoryService.resolveArtifact(root: root, artifact: "   "))
        XCTAssertNil(HistoryService.resolveArtifact(root: root, artifact: "."))
        XCTAssertNil(HistoryService.resolveArtifact(root: root, artifact: "../x.zip"))
        XCTAssertNil(HistoryService.resolveArtifact(root: root, artifact: "/etc/passwd"))
        XCTAssertNil(HistoryService.resolveArtifact(root: root, artifact: "link/secret.zip"))
        XCTAssertNil(HistoryService.resolveArtifact(root: base.appendingPathComponent("ghost"), artifact: "out/a.zip"))
    }

    // MARK: - Workspace scoping & aggregation

    func testLoadHistoryScopedWorkspace() throws {
        let base = makeBase("scoped")
        defer { try? FileManager.default.removeItem(at: base) }
        let root = base.appendingPathComponent("root", isDirectory: true)
        let a = root.appendingPathComponent("apps/a", isDirectory: true)
        let b = root.appendingPathComponent("apps/b", isDirectory: true)
        try writeFile("[workspace]\nmembers = [\"apps/a\", \"apps/b\", \"apps/missing\"]\n", to: root.appendingPathComponent("polypack.toml").path)
        try writeFile("[package]\nname = \"a\"\n", to: a.appendingPathComponent("polypack.toml").path)
        try writeFile("[package]\nname = \"b\"\n", to: b.appendingPathComponent("polypack.toml").path)
        try writeHistory(root: a, lines: [
            "{\"schema_version\":1,\"build_id\":\"b-a\",\"ts\":3000,\"target\":\"web\",\"event\":\"packaged\",\"status\":\"success\",\"duration_ms\":1500,\"artifact\":\"dist/a.zip\"}"
        ])
        try writeHistory(root: b, lines: [
            "{\"schema_version\":1,\"build_id\":\"b-b1\",\"ts\":2000,\"target\":\"web\",\"event\":\"packaged\",\"status\":\"failed\",\"duration_ms\":800,\"error_code\":\"polypack::E_X_0001\"}",
            "{\"schema_version\":1,\"build_id\":\"b-b2\",\"ts\":4000,\"target\":\"android\",\"event\":\"packaged\",\"status\":\"success\",\"duration_ms\":2500}"
        ])

        let scoped = HistoryService.loadHistoryScoped(root: root)
        XCTAssertTrue(scoped.workspace)
        XCTAssertEqual(scoped.members.map { $0.id }, ["a", "b"])
        XCTAssertEqual(scoped.members[0].root.lastPathComponent, "a")
        XCTAssertEqual(scoped.records.count, 3)
        XCTAssertEqual(scoped.skipped, 0)
        XCTAssertTrue(scoped.error?.contains("apps/missing") ?? false)
        XCTAssertEqual(Set(scoped.records.compactMap { $0.member }), ["a", "b"])

        let groups = HistoryService.aggregateScoped(records: scoped.records, limit: 10, targetFilter: nil, memberFilter: nil)
        XCTAssertEqual(groups.map { $0.target }, ["android", "web"])
        let android = groups[0]
        XCTAssertEqual(android.latestStatus, "success")
        XCTAssertEqual(android.latestTs, 4000)
        XCTAssertEqual(android.latestDurationMs, 2500)
        XCTAssertEqual(android.latestMember, "b")
        XCTAssertEqual(android.latestRoot.lastPathComponent, "b")
        XCTAssertEqual(android.successCount, 1)
        XCTAssertEqual(android.warningCount, 0)
        XCTAssertEqual(android.failureCount, 0)
        XCTAssertEqual(android.recent.count, 1)
        let web = groups[1]
        XCTAssertEqual(web.latestStatus, "success")
        XCTAssertEqual(web.latestTs, 3000)
        XCTAssertEqual(web.latestDurationMs, 1500)
        XCTAssertEqual(web.artifact, "dist/a.zip")
        XCTAssertEqual(web.latestMember, "a")
        XCTAssertEqual(web.latestRoot.lastPathComponent, "a")
        XCTAssertEqual(web.successCount, 1)
        XCTAssertEqual(web.failureCount, 1)

        let byB = HistoryService.aggregateScoped(records: scoped.records, limit: 10, targetFilter: nil, memberFilter: "b")
        XCTAssertEqual(byB.map { $0.target }, ["android", "web"])
        XCTAssertEqual(byB[1].latestStatus, "failed")
        XCTAssertEqual(byB[1].latestTs, 2000)
        XCTAssertEqual(byB[1].errorCode, "polypack::E_X_0001")
        XCTAssertEqual(byB[1].latestMember, "b")
        XCTAssertEqual(byB[1].failureCount, 1)
        XCTAssertEqual(byB[1].successCount, 0)
        XCTAssertEqual(byB[1].recent.count, 1)

        let webOnly = HistoryService.aggregateScoped(records: scoped.records, limit: 10, targetFilter: "web", memberFilter: nil)
        XCTAssertEqual(webOnly.map { $0.target }, ["web"])
        XCTAssertEqual(webOnly[0].latestMember, "a")

        let limited = HistoryService.aggregateScoped(records: scoped.records, limit: 1, targetFilter: nil, memberFilter: nil)
        XCTAssertEqual(limited.map { $0.recent.count }, [1, 1])
        XCTAssertEqual(limited[1].recent.first?.record.buildId, "b-a")
        let unlimited = HistoryService.aggregateScoped(records: scoped.records, limit: 0, targetFilter: nil, memberFilter: nil)
        XCTAssertEqual(unlimited[1].recent.count, 2)

        XCTAssertEqual(HistoryService.availableTargets(records: scoped.records, memberFilter: nil), ["android", "web"])
        XCTAssertEqual(HistoryService.availableTargets(records: scoped.records, memberFilter: "a"), ["web"])
        XCTAssertEqual(HistoryService.availableTargets(records: scoped.records, memberFilter: "b"), ["android", "web"])
    }

    func testAggregateSortingAndTies() {
        let rootA = URL(fileURLWithPath: "/w/a", isDirectory: true)
        let rootB = URL(fileURLWithPath: "/w/b", isDirectory: true)
        let r1 = MemberRecord(member: "a", root: rootA, record: makeRecord(buildId: "b1", ts: 100, target: "web", status: "warning", durationMs: 50))
        let r2 = MemberRecord(member: "a", root: rootA, record: makeRecord(buildId: "b2", ts: 200, target: "web", status: "failed", durationMs: 70, errorCode: "E_X"))
        let r3 = MemberRecord(member: "a", root: rootA, record: makeRecord(buildId: "b1", ts: 200, target: "web", status: "success", durationMs: 90))
        let r4 = MemberRecord(member: "b", root: rootB, record: makeRecord(buildId: "b0", ts: 200, target: "linux", status: "success", durationMs: 10))
        let r5 = MemberRecord(member: "b", root: rootB, record: makeRecord(buildId: "b9", ts: 50, target: "android", status: "success", durationMs: 10))

        let groups = HistoryService.aggregateScoped(records: [r1, r2, r3, r4, r5], limit: 0, targetFilter: nil, memberFilter: nil)
        XCTAssertEqual(groups.map { $0.target }, ["linux", "web", "android"])
        let web = groups[1]
        XCTAssertEqual(web.latestStatus, "failed")
        XCTAssertEqual(web.latestTs, 200)
        XCTAssertEqual(web.latestDurationMs, 70)
        XCTAssertEqual(web.errorCode, "E_X")
        XCTAssertEqual(web.recent.map { $0.record.buildId }, ["b2", "b1", "b1"])
        XCTAssertEqual(web.recent.map { $0.record.status }, ["failed", "success", "warning"])
        XCTAssertEqual(web.successCount, 1)
        XCTAssertEqual(web.warningCount, 1)
        XCTAssertEqual(web.failureCount, 1)
    }

    func testHistorySignatureAndWorkspaceMemberId() throws {
        let base = makeBase("sig")
        defer { try? FileManager.default.removeItem(at: base) }
        let root = base.appendingPathComponent("root", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)

        XCTAssertEqual(HistoryService.historySignature(root: root), "-|")
        try writeHistory(root: root, lines: [
            "{\"schema_version\":1,\"build_id\":\"b1\",\"ts\":1000,\"target\":\"web\",\"event\":\"built\",\"status\":\"success\",\"duration_ms\":500}"
        ])
        let sig1 = HistoryService.historySignature(root: root)
        XCTAssertNotEqual(sig1, "-|")
        XCTAssertTrue(sig1.hasPrefix("1"))
        try writeHistory(root: root, lines: [
            "{\"schema_version\":1,\"build_id\":\"b1\",\"ts\":1000,\"target\":\"web\",\"event\":\"built\",\"status\":\"success\",\"duration_ms\":500}",
            "{\"schema_version\":1,\"build_id\":\"b2\",\"ts\":2000,\"target\":\"web\",\"event\":\"built\",\"status\":\"success\",\"duration_ms\":500}"
        ])
        let sig2 = HistoryService.historySignature(root: root)
        XCTAssertNotEqual(sig1, sig2)
        XCTAssertEqual(sig1.filter { $0 == "|" }.count, 1)

        XCTAssertEqual(HistoryService.workspaceMemberId("apps/demo"), "demo")
        XCTAssertEqual(HistoryService.workspaceMemberId("apps/demo/"), "demo")
        XCTAssertEqual(HistoryService.workspaceMemberId("  apps/my app  "), "my app")
        XCTAssertEqual(HistoryService.workspaceMemberId("apps\\demo"), "demo")
        XCTAssertEqual(HistoryService.workspaceMemberId("single"), "single")
    }

    // MARK: - Formatting

    func testTimestampFormatting() {
        XCTAssertEqual(HistoryService.formatTimestampUTC(0), "1970-01-01 00:00")
        XCTAssertEqual(HistoryService.formatTimestampOffset(0, offsetSecs: 0), "1970-01-01 00:00")
        XCTAssertEqual(HistoryService.formatTimestampUTC(86_399_000), "1970-01-01 23:59")
        XCTAssertEqual(HistoryService.formatTimestampUTC(86_400_000), "1970-01-02 00:00")
        XCTAssertEqual(HistoryService.formatTimestampUTC(1_700_000_000_000), "2023-11-14 22:13")
        XCTAssertEqual(HistoryService.formatTimestampOffset(1_700_000_000_000, offsetSecs: 3600), "2023-11-14 23:13")
        XCTAssertEqual(HistoryService.formatTimestampOffset(1_700_000_000_000, offsetSecs: -3600), "2023-11-14 21:13")
        XCTAssertEqual(HistoryService.formatTimestampOffset(59_999, offsetSecs: 0), "1970-01-01 00:00")

        let ts: UInt64 = 1_700_000_000_000
        let offset = HistoryService.localUTCOffsetSecs(ts)
        let local = HistoryService.formatTimestampOffset(ts, offsetSecs: offset)
        let utc = HistoryService.formatTimestampUTC(ts)
        let expectedLocalUTC = offset == 0 ? "\(local) (UTC)" : "\(local) (UTC \(utc))"
        XCTAssertEqual(HistoryService.formatTimestampLocalUTC(ts), expectedLocalUTC)

        let localStamp = HistoryService.formatTimestamp(ts)
        XCTAssertEqual(localStamp.count, 19)
        XCTAssertTrue(localStamp.hasPrefix("2023-11-1"))
        XCTAssertEqual(localStamp[localStamp.index(localStamp.startIndex, offsetBy: 10)], " ")
    }

    func testDurationFormatting() {
        XCTAssertEqual(HistoryService.formatDuration(0), "0 ms")
        XCTAssertEqual(HistoryService.formatDuration(500), "500 ms")
        XCTAssertEqual(HistoryService.formatDuration(999), "999 ms")
        XCTAssertEqual(HistoryService.formatDuration(1000), "1.0 s")
        XCTAssertEqual(HistoryService.formatDuration(1500), "1.5 s")
        XCTAssertEqual(HistoryService.formatDuration(60_000), "1m 0s")
        XCTAssertEqual(HistoryService.formatDuration(65_000), "1m 5s")
        XCTAssertEqual(HistoryService.formatDuration(125_000), "2m 5s")
        XCTAssertEqual(HistoryService.formatDuration(3_600_000), "60m 0s")
    }
}
