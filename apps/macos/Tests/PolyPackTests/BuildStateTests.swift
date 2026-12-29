import XCTest
@testable import PolyPack

final class BuildStateTests: XCTestCase {
    private func event(_ object: [String: Any]) -> JSONValue {
        JSONValue(any: object)
    }

    func testApplyLineRejectsNonJSON() {
        var state = BuildUiState()
        XCTAssertFalse(state.applyLine("not json at all"))
        XCTAssertFalse(state.applyLine(""))
        XCTAssertTrue(state.logs.isEmpty)
        XCTAssertTrue(state.applyLine("{\"event\":\"planned\",\"targets\":[\"web\"],\"excluded\":[]}"))
        XCTAssertEqual(state.targetsPlanned, ["web"])
        XCTAssertEqual(state.targets.count, 1)
        XCTAssertEqual(state.stages["plan"], .done)
    }

    func testUnknownEventsAreOnlyLogged() {
        var state = BuildUiState()
        state.apply(event(["event": "something_new", "foo": "bar"]))
        XCTAssertEqual(state.logs.count, 1)
        XCTAssertTrue(state.targets.isEmpty)
        XCTAssertEqual(state.stages["plan"], .pending)
    }

    func testTargetPhaseOrderingAndLabels() {
        XCTAssertTrue(TargetPhase.planned < TargetPhase.probed)
        XCTAssertTrue(TargetPhase.verified < TargetPhase.done)
        XCTAssertTrue(TargetPhase.done.isTerminal)
        XCTAssertTrue(TargetPhase.skipped.isTerminal)
        XCTAssertTrue(TargetPhase.cancelled.isTerminal)
        XCTAssertTrue(TargetPhase.failed.isTerminal)
        XCTAssertFalse(TargetPhase.verified.isTerminal)
        XCTAssertEqual(TargetPhase.compiled.labelKey, "build.stage_compile")
        XCTAssertEqual(TargetPhase.done.labelKey, "state.succeeded")
        XCTAssertEqual(BuildStage.order, ["plan", "probe", "compile", "bundle", "package", "sign", "verify"])
        XCTAssertEqual(BuildStage.labelKey("bundle"), "build.stage_bundle")
        XCTAssertEqual(BuildStage.labelKey("budget"), "build.stage_budget")
        XCTAssertEqual(BuildStage.labelKey("unknown"), "state.running")
    }

    func testTargetAdvanceIgnoresTerminalAndBackwardMoves() {
        var target = TargetState(id: "web")
        target.advance(.compiled)
        XCTAssertEqual(target.phase, .compiled)
        target.advance(.probed)
        XCTAssertEqual(target.phase, .compiled)
        target.advance(.failed)
        target.advance(.done)
        XCTAssertEqual(target.phase, .failed)
        XCTAssertFalse(target.hasOutput)
        target.format = "zip"
        XCTAssertTrue(target.hasOutput)
    }

    func testBudgetExceededRules() {
        XCTAssertFalse(BudgetInfo(target: "linux", format: "deb", bytes: 100, limit: 100, policy: "warn", code: nil).exceeded)
        XCTAssertTrue(BudgetInfo(target: "linux", format: "deb", bytes: 101, limit: 100, policy: "warn", code: nil).exceeded)
        XCTAssertTrue(BudgetInfo(target: "linux", format: "deb", bytes: 10, limit: 100, policy: "warn", code: "polypack::E_BUDGET_0001").exceeded)
    }

    func testSkipTargetForMessage() {
        XCTAssertEqual(
            BuildUiState.skipTargetForMessage("目标 android 未打包：缺少 aapt2", planned: ["linux", "android"]),
            "android"
        )
        XCTAssertEqual(
            BuildUiState.skipTargetForMessage("目标 web 未签名：无凭据", planned: ["web"]),
            "web"
        )
        XCTAssertEqual(
            BuildUiState.skipTargetForMessage("目标 web 的校验器未接入：sbom-x", planned: ["web"]),
            "web"
        )
        XCTAssertEqual(
            BuildUiState.skipTargetForMessage("目标 ios 未校验：跳过", planned: ["web"]),
            nil
        )
        XCTAssertNil(BuildUiState.skipTargetForMessage("未派生 ICO", planned: ["linux"]))
    }

    func testSynthesizeFailure() {
        let diag = BuildUiState.synthesizeFailure(
            stage: "compile",
            exitCode: 1,
            stderr: "warning: x\n[polypack::E_COMPILE_0001] boom\n"
        )
        XCTAssertEqual(diag.code, "polypack::E_COMPILE_0001")
        XCTAssertEqual(diag.message, "boom")
        XCTAssertEqual(diag.stage, "compile")

        let tail = BuildUiState.synthesizeFailure(stage: "sign", exitCode: 2, stderr: "line one\nlast line\n\n")
        XCTAssertNil(tail.code)
        XCTAssertEqual(tail.message, "last line")

        let codeOnly = BuildUiState.synthesizeFailure(stage: "plan", exitCode: 7, stderr: "")
        XCTAssertNil(codeOnly.code)
        XCTAssertTrue(codeOnly.message.contains("7"))

        let signal = BuildUiState.synthesizeFailure(stage: "plan", exitCode: nil, stderr: "")
        XCTAssertNil(signal.code)
        XCTAssertFalse(signal.message.isEmpty)
    }

    func testFailedEventEnrichedFromStderrDiagnostic() {
        var state = BuildUiState()
        state.apply(event(["event": "planned", "targets": ["web"], "excluded": []]))
        state.apply(event(["event": "failed", "stage": "sign", "target": "web", "message": ""]))
        let outcome = state.finish(
            exitOk: false,
            exitCode: 1,
            stderr: "log\n[polypack::E_SIG_0001] keychain locked\n",
            cancelled: false
        )
        XCTAssertEqual(outcome.status, .failed)
        XCTAssertEqual(outcome.error?.code, "polypack::E_SIG_0001")
        XCTAssertEqual(outcome.error?.message, "keychain locked")
        XCTAssertEqual(state.targets[0].phase, .failed)
        XCTAssertEqual(state.targets[0].failure, outcome.error)
        XCTAssertEqual(state.stages["sign"], .failed)
    }

    func testFailedEventFallsBackToHint() {
        var state = BuildUiState()
        state.apply(event(["event": "planned", "targets": ["web"], "excluded": []]))
        state.apply(event([
            "event": "failed", "stage": "compile", "code": "polypack::E_CUSTOM_0001",
            "hint": "install the linker", "message": ""
        ]))
        let outcome = state.finish(exitOk: false, exitCode: 1, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.error?.code, "polypack::E_CUSTOM_0001")
        XCTAssertEqual(outcome.error?.message, "install the linker")
    }

    func testExitOkConvertsPendingStagesToSkipped() {
        var state = BuildUiState()
        state.apply(event(["event": "planned", "targets": ["web"], "excluded": []]))
        state.apply(event(["event": "probed", "found": [], "missing": []]))
        state.apply(event(["event": "cached", "hit": false, "target": "web", "branch": "compile"]))
        XCTAssertEqual(state.stages["compile"], .running)
        XCTAssertEqual(state.targets[0].phase, .probed)

        let outcome = state.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .done)
        XCTAssertEqual(state.stages["compile"], .done)
        XCTAssertEqual(state.stages["bundle"], .skipped)
        XCTAssertEqual(state.stages["verify"], .skipped)
        XCTAssertEqual(state.targets[0].phase, .done)
    }

    func testExitWithoutFailureEventSynthesizesFailure() {
        var state = BuildUiState()
        state.apply(event(["event": "planned", "targets": ["web"], "excluded": []]))
        state.apply(event(["event": "probed", "found": [], "missing": []]))
        state.apply(event(["event": "cached", "hit": false, "target": "web", "branch": "compile"]))

        let outcome = state.finish(exitOk: false, exitCode: 2, stderr: "error: boom\n", cancelled: false)
        XCTAssertEqual(outcome.status, .failed)
        XCTAssertEqual(outcome.error?.stage, "compile")
        XCTAssertEqual(outcome.error?.message, "error: boom")
        XCTAssertEqual(state.stages["compile"], .failed)
        XCTAssertEqual(state.targets[0].phase, .failed)
    }

    func testVerifyFailureAndSkippedEventProduceWarningOutcome() {
        var state = BuildUiState()
        state.apply(event(["event": "planned", "targets": ["web", "android"], "excluded": []]))
        state.apply(event(["event": "probed", "found": [], "missing": []]))
        state.apply(event(["event": "verified", "checker": "html", "ok": false, "target": "web"]))
        XCTAssertEqual(state.verifyFailures, 1)
        XCTAssertEqual(state.stages["verify"], .warning)
        state.apply(event(["event": "skipped", "stage": "package", "target": "android", "reason": "no aapt2"]))
        XCTAssertEqual(state.targets.first { $0.id == "android" }?.phase, .skipped)
        XCTAssertEqual(state.targets.first { $0.id == "android" }?.skippedReason, "no aapt2")
        XCTAssertEqual(state.stages["package"], .warning)

        let outcome = state.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .warning)
        XCTAssertEqual(state.targets.first { $0.id == "web" }?.phase, .done)
        XCTAssertEqual(state.targets.first { $0.id == "android" }?.phase, .skipped)
    }

    func testWarningDoesNotSkipTargetThatAlreadyHasOutput() {
        var state = BuildUiState()
        state.apply(event(["event": "planned", "targets": ["linux"], "excluded": []]))
        state.apply(event(["event": "probed", "found": [], "missing": []]))
        state.apply(event(["event": "packaged", "format": "appimage", "bytes": 10, "target": "linux", "path": "/tmp/x"]))
        state.apply(event(["event": "warning", "stage": "sign", "message": "目标 linux 未签名：后续里程碑"]))
        XCTAssertEqual(state.targets[0].phase, .packaged)
        XCTAssertNil(state.targets[0].skippedReason)
        XCTAssertNil(state.warnings.first?.skippedTarget)
        XCTAssertEqual(state.stages["sign"], .warning)
        let outcome = state.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .warning)
    }
}
