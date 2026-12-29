import XCTest
@testable import PolyPack

final class VerifyStateTests: XCTestCase {
    private func event(_ object: [String: Any]) -> JSONValue {
        JSONValue(any: object)
    }

    private func fed(_ objects: [[String: Any]]) -> VerifyUiState {
        var state = VerifyUiState()
        for object in objects { state.apply(event(object)) }
        return state
    }

    func testVerdicts() {
        var target = TargetVerifyState(id: "linux")
        XCTAssertEqual(target.verdict, .pending)

        target.skippedReasons.append("no keyring")
        XCTAssertEqual(target.verdict, .skipped)

        target.checks.append(CheckResult(checker: "appimage-structure", ok: true))
        XCTAssertEqual(target.verdict, .passed)
        XCTAssertFalse(target.hasSbom)

        target.checks.append(CheckResult(checker: "sbom-cyclonedx", ok: true))
        XCTAssertTrue(target.hasSbom)
        XCTAssertTrue(target.checks[1].isSbom)

        target.checks.append(CheckResult(checker: "appstream-validate", ok: false))
        XCTAssertEqual(target.verdict, .failed)

        var reproTarget = TargetVerifyState(id: "web")
        reproTarget.checks.append(CheckResult(checker: "sbom-spdx", ok: true))
        reproTarget.repro.append(ReproResult(
            target: "web", format: "zip", kind: "zip", digest: "abc",
            files: ["index.html"], mismatches: [], matched: false
        ))
        XCTAssertEqual(reproTarget.verdict, .failed)
        reproTarget.repro[0].matched = true
        XCTAssertEqual(reproTarget.verdict, .passed)

        var failedTarget = TargetVerifyState(id: "x")
        failedTarget.failure = Failure(stage: "verify", code: nil, hint: nil, message: "boom")
        XCTAssertEqual(failedTarget.verdict, .failed)
    }

    func testFoldChecksWarningsAndSkipped() {
        var state = VerifyUiState()
        XCTAssertFalse(state.applyLine("not json"))
        XCTAssertTrue(state.applyLine("{\"event\":\"verified\",\"target\":\"linux\",\"checker\":\"appimage-structure\",\"ok\":true}"))
        XCTAssertTrue(state.applyLine("{\"event\":\"verified\",\"target\":\"linux\",\"checker\":\"sbom-cyclonedx\",\"ok\":true}"))
        XCTAssertEqual(state.targets.count, 1)
        XCTAssertEqual(state.targets[0].id, "linux")
        XCTAssertEqual(state.targets[0].checks.count, 2)
        XCTAssertTrue(state.targets[0].hasSbom)
        XCTAssertEqual(state.targets[0].verdict, .passed)

        state.apply(event(["event": "skipped", "stage": "package", "target": "linux", "reason": "ignored stage"]))
        XCTAssertTrue(state.targets[0].skippedReasons.isEmpty)
        state.apply(event(["event": "skipped", "stage": "verify", "target": "linux", "reason": "missing keyring"]))
        state.apply(event(["event": "skipped", "stage": "verify", "target": "linux", "reason": "missing keyring"]))
        XCTAssertEqual(state.targets[0].skippedReasons, ["missing keyring"])

        state.apply(event(["event": "warning", "message": "SBOM 工具未安装，已跳过 SBOM 生成"]))
        state.apply(event(["event": "warning", "message": "SBOM 工具未安装，已跳过 SBOM 生成"]))
        state.apply(event(["event": "warning", "message": "签名缺失"]))
        state.apply(event(["event": "warning", "message": "签名缺失"]))
        state.apply(event(["event": "warning", "message": ""]))
        XCTAssertEqual(state.sbomNotes.count, 1)
        XCTAssertEqual(state.warnings, ["签名缺失"])
    }

    func testSingleTargetFallbackAndReproducible() {
        var state = VerifyUiState()
        state.apply(event(["event": "verified", "checker": "html", "ok": true]))
        XCTAssertEqual(state.targets.count, 1)
        XCTAssertEqual(state.targets[0].id, "")
        state.apply(event([
            "event": "verify-reproducible", "format": "zip", "kind": "zip", "digest": "d1",
            "files": ["a", "b"], "mismatches": [], "match": true
        ]))
        XCTAssertEqual(state.targets[0].id, "")
        let repro = state.targets[0].repro
        XCTAssertEqual(repro.count, 1)
        XCTAssertEqual(repro[0].files, ["a", "b"])
        XCTAssertTrue(repro[0].matched)
        XCTAssertEqual(repro[0].digest, "d1")
        XCTAssertEqual(state.targets[0].verdict, .passed)
    }

    func testFinishBranches() {
        var pass = fed([
            ["event": "verified", "target": "web", "checker": "html", "ok": true]
        ])
        let passOutcome = pass.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(passOutcome.status, .done)
        XCTAssertNil(passOutcome.error)

        var sbomWarn = fed([
            ["event": "verified", "target": "web", "checker": "html", "ok": true],
            ["event": "warning", "message": "SBOM 生成跳过"]
        ])
        XCTAssertEqual(
            sbomWarn.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false).status,
            .warning
        )

        var failedCheck = fed([
            ["event": "verified", "target": "web", "checker": "html", "ok": false]
        ])
        XCTAssertEqual(failedCheck.targets[0].verdict, .failed)
        XCTAssertEqual(
            failedCheck.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false).status,
            .warning
        )

        var skipped = fed([
            ["event": "skipped", "stage": "verify", "target": "ios", "reason": "no xcode"]
        ])
        XCTAssertEqual(skipped.targets[0].verdict, .skipped)
        XCTAssertEqual(
            skipped.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false).status,
            .warning
        )

        var cancelled = fed([
            ["event": "verified", "target": "web", "checker": "html", "ok": true]
        ])
        let cOutcome = cancelled.finish(exitOk: false, exitCode: 15, stderr: "", cancelled: true)
        XCTAssertEqual(cOutcome.status, .cancelled)
        XCTAssertEqual(cOutcome.exitCode, 15)
        XCTAssertNil(cOutcome.error)

        var failedEvent = fed([
            ["event": "failed", "stage": "verify", "target": "web", "message": ""]
        ])
        let fOutcome = failedEvent.finish(
            exitOk: false, exitCode: 1, stderr: "[polypack::E_VERIFY_0001] signature mismatch\n", cancelled: false
        )
        XCTAssertEqual(fOutcome.status, .failed)
        XCTAssertEqual(fOutcome.error?.code, "polypack::E_VERIFY_0001")
        XCTAssertEqual(fOutcome.error?.message, "signature mismatch")
        XCTAssertEqual(failedEvent.targets.first { $0.id == "web" }?.verdict, .failed)

        var synth = fed([])
        let sOutcome = synth.finish(exitOk: false, exitCode: 3, stderr: "last stderr line\n", cancelled: false)
        XCTAssertEqual(sOutcome.status, .failed)
        XCTAssertEqual(sOutcome.error?.stage, "verify")
        XCTAssertEqual(sOutcome.error?.message, "last stderr line")
        XCTAssertEqual(synth.outcome, sOutcome)

        var emptyFail = fed([])
        let eOutcome = emptyFail.finish(exitOk: false, exitCode: 9, stderr: "", cancelled: false)
        XCTAssertEqual(eOutcome.status, .failed)
        XCTAssertTrue(eOutcome.error?.message.contains("9") ?? false)
    }

    func testVerifyArgsBuilder() {
        let single = VerifyArgs.build(
            config: "/p/polypack.toml",
            scope: .single,
            targets: ["linux", "web"],
            options: VerifyOptions(reproducible: true, allowSkipped: false, sbom: true)
        )
        XCTAssertEqual(single, [
            "verify", "--config", "/p/polypack.toml",
            "--target", "linux", "--target", "web",
            "--reproducible", "--sbom"
        ])
        XCTAssertEqual(
            VerifyArgs.build(config: "c", scope: .workspace, targets: ["web"], options: VerifyOptions(allowSkipped: true)),
            ["verify", "--config", "c", "--workspace", "--allow-skipped"]
        )
        XCTAssertEqual(
            VerifyArgs.build(config: "c", scope: .member("demo"), targets: [], options: VerifyOptions()),
            ["verify", "--config", "c", "--app", "demo"]
        )
        XCTAssertEqual(VerifyScope.memberId("apps/demo/"), "demo")
        XCTAssertEqual(VerifyScope.memberId("  apps/my-app  "), "my-app")
    }

    func testSbomPaths() throws {
        let root = URL(fileURLWithPath: "/work/demo", isDirectory: true)
        XCTAssertEqual(SbomPaths.root(root).path, "/work/demo/.polypack/sbom")
        XCTAssertEqual(SbomPaths.dir(root: root, target: "web").path, "/work/demo/.polypack/sbom/web")
        XCTAssertNil(SbomPaths.outputDir(root: root, workspaceMembers: [], targets: []))
        XCTAssertEqual(SbomPaths.outputDir(root: root, workspaceMembers: [], targets: ["web"])?.path, "/work/demo/.polypack/sbom")

        let ancestorA = SbomPaths.commonAncestor([
            URL(fileURLWithPath: "/a/b/c"), URL(fileURLWithPath: "/a/b/d/e")
        ])
        XCTAssertEqual(ancestorA?.path, "/a/b")
        XCTAssertNil(SbomPaths.commonAncestor([]))

        let temp = FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-sbom-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: temp) }
        let fm = FileManager.default
        try fm.createDirectory(at: temp.appendingPathComponent("apps/a/.polypack/sbom/web"), withIntermediateDirectories: true)
        try fm.createDirectory(at: temp.appendingPathComponent("apps/b/.polypack/sbom/web"), withIntermediateDirectories: true)

        let none = SbomPaths.outputDir(root: temp, workspaceMembers: ["apps/a"], targets: ["ios"])
        XCTAssertEqual(none, temp)
        let single = SbomPaths.outputDir(root: temp, workspaceMembers: ["apps/a"], targets: ["web"])
        XCTAssertTrue(single?.path.hasSuffix("/apps/a/.polypack/sbom/web") ?? false)
        let both = SbomPaths.outputDir(root: temp, workspaceMembers: ["apps/a", "apps/b"], targets: ["web"])
        XCTAssertTrue(both?.path.hasSuffix("/apps") ?? false)
    }
}
