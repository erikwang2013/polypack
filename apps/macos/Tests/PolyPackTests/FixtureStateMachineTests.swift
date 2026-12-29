import XCTest
@testable import PolyPack

/// Folds the shared CLI fixtures (`apps/shared/fixtures/*.jsonl`) through the
/// macOS state machines and asserts the terminal outcomes.
final class FixtureStateMachineTests: XCTestCase {
    private func fixtureText(_ name: String) throws -> String {
        var url = URL(fileURLWithPath: #filePath)
        // .../apps/macos/Tests/PolyPackTests/<file> → .../apps
        for _ in 0..<4 { url = url.deletingLastPathComponent() }
        let path = url.appendingPathComponent("shared/fixtures/\(name).jsonl")
        return try String(contentsOf: path, encoding: .utf8)
    }

    private func applyBuildFixture(_ name: String) throws -> BuildUiState {
        let text = try fixtureText(name)
        var state = BuildUiState()
        for line in text.split(whereSeparator: \.isNewline) {
            let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty { continue }
            XCTAssertTrue(state.applyLine(String(trimmed)), "fixture line is not JSON: \(trimmed)")
        }
        return state
    }

    private func fixtureEvents(_ name: String) throws -> [JSONValue] {
        let text = try fixtureText(name)
        return text.split(whereSeparator: \.isNewline).compactMap { JSONValue(string: String($0)) }
    }

    // MARK: - Build fixtures

    func testSuccessFixture() throws {
        var state = try applyBuildFixture("success")
        XCTAssertEqual(state.plugins.count, 1)
        XCTAssertEqual(state.plugins.first?.plugin, "acme.audit")
        XCTAssertEqual(state.plugins.first?.fsRead, ["assets"])
        XCTAssertEqual(state.plugins.first?.net, ["api.example.com"])
        XCTAssertEqual(state.targetsPlanned, ["linux"])
        XCTAssertEqual(state.probesFound, ["rust"])
        XCTAssertTrue(state.probesMissing.contains("android-sdk"))
        XCTAssertEqual(state.cachedHits, 0)
        XCTAssertEqual(state.cachedMisses, 2)
        XCTAssertEqual(state.artifacts.count, 1)
        XCTAssertEqual(state.artifacts.first?.path, "/work/demo/.polypack/packages/linux/app.AppImage")
        XCTAssertEqual(state.artifacts.first?.bytes, 18_432_000)
        XCTAssertEqual(state.budgets.count, 1)
        XCTAssertFalse(state.budgets[0].exceeded)
        XCTAssertEqual(state.verified.count, 2)
        XCTAssertTrue(state.verified.allSatisfy { $0.ok })
        XCTAssertEqual(state.targets.count, 1)
        XCTAssertEqual(state.targets[0].phase, .verified)
        XCTAssertEqual(state.targets[0].compileCached, false)
        XCTAssertEqual(state.targets[0].bundleCached, false)

        let outcome = state.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .done)
        XCTAssertNil(outcome.error)
        XCTAssertEqual(state.outcome, outcome)
        XCTAssertEqual(state.targets[0].phase, .done)
        XCTAssertEqual(state.stages["plan"], .done)
        XCTAssertEqual(state.stages["compile"], .done)
        XCTAssertEqual(state.stages["bundle"], .done)
        XCTAssertEqual(state.stages["package"], .done)
        XCTAssertEqual(state.stages["verify"], .done)
        // No signing happened, so the pending sign stage is reported as skipped.
        XCTAssertEqual(state.stages["sign"], .skipped)
    }

    func testCachedFixture() throws {
        var state = try applyBuildFixture("cached")
        XCTAssertEqual(state.cachedHits, 2)
        XCTAssertEqual(state.cachedMisses, 0)
        XCTAssertEqual(state.targets[0].compileCached, true)
        XCTAssertEqual(state.targets[0].bundleCached, true)
        XCTAssertEqual(state.targets[0].format, "appimage")
        XCTAssertEqual(state.targets[0].bytes, 18_432_000)
        XCTAssertEqual(state.targets[0].phase, .verified)
        XCTAssertEqual(state.verified.count, 2)

        let outcome = state.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .done)
        XCTAssertNil(outcome.error)
        XCTAssertEqual(state.targets[0].phase, .done)
    }

    func testFailedFixture() throws {
        var state = try applyBuildFixture("failed")
        XCTAssertEqual(state.cachedMisses, 1)
        XCTAssertEqual(state.targets[0].compileCached, false)
        XCTAssertEqual(state.targets[0].phase, .failed)
        XCTAssertEqual(state.stages["compile"], .failed)
        XCTAssertEqual(state.failed?.code, "polypack::E_COMPILE_0001")
        XCTAssertEqual(state.failed?.stage, "compile")
        XCTAssertNotNil(state.failed?.hint)

        let outcome = state.finish(exitOk: false, exitCode: 1, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .failed)
        XCTAssertEqual(outcome.exitCode, 1)
        XCTAssertEqual(outcome.error?.code, "polypack::E_COMPILE_0001")
        XCTAssertEqual(outcome.error?.stage, "compile")
        XCTAssertEqual(outcome.error?.message, state.failed?.message)
        XCTAssertFalse(outcome.error?.message.isEmpty ?? true)
        XCTAssertEqual(state.targets[0].failure, outcome.error)
        XCTAssertEqual(state.stages["plan"], .done)
        XCTAssertEqual(state.stages["probe"], .done)
        XCTAssertEqual(state.stages["verify"], .pending)
    }

    func testWarningFixture() throws {
        var state = try applyBuildFixture("warning")
        XCTAssertEqual(state.targetsPlanned, ["linux"])
        XCTAssertEqual(state.targetsExcluded.count, 1)
        XCTAssertTrue(state.targetsExcluded[0].hasPrefix("macos"))
        XCTAssertEqual(state.warnings.count, 6)
        XCTAssertEqual(state.budgets.count, 1)
        XCTAssertTrue(state.budgets[0].exceeded)
        XCTAssertEqual(state.budgets[0].code, "polypack::E_BUDGET_0001")
        XCTAssertEqual(state.verified.count, 2)

        // A warning-stage status is sticky: later done events do not clear it.
        XCTAssertEqual(state.stages["compile"], .warning)
        XCTAssertEqual(state.stages["bundle"], .warning)
        XCTAssertEqual(state.stages["package"], .warning)
        XCTAssertEqual(state.stages["sign"], .warning)
        XCTAssertEqual(state.stages["verify"], .warning)
        XCTAssertEqual(state.stages["plan"], .done)

        // The "目标 linux 未签名：" warning marks the target skipped.
        XCTAssertEqual(state.targets.count, 1)
        XCTAssertEqual(state.targets[0].phase, .skipped)
        XCTAssertNotNil(state.targets[0].skippedReason)
        XCTAssertEqual(state.targets[0].verifyResults.count, 2)
        XCTAssertEqual(state.warnings.first { $0.skippedTarget != nil }?.skippedTarget, "linux")

        let outcome = state.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .warning)
        XCTAssertNil(outcome.error)
        XCTAssertEqual(state.targets[0].phase, .skipped)
        XCTAssertEqual(state.stages["verify"], .warning)
    }

    func testSkipFixture() throws {
        var state = try applyBuildFixture("skip")
        XCTAssertEqual(state.targetsPlanned, ["linux", "android"])
        XCTAssertEqual(state.targets.count, 2)
        XCTAssertEqual(state.cachedMisses, 2)
        XCTAssertEqual(state.warnings.count, 1)
        XCTAssertEqual(state.warnings[0].skippedTarget, "android")
        let android = try XCTUnwrap(state.targets.first { $0.id == "android" })
        let linux = try XCTUnwrap(state.targets.first { $0.id == "linux" })
        XCTAssertEqual(android.phase, .skipped)
        XCTAssertTrue(android.skippedReason?.contains("aapt2") ?? false)
        XCTAssertEqual(linux.phase, .verified)
        XCTAssertEqual(linux.format, "appimage")
        XCTAssertEqual(linux.verifyResults.count, 2)
        XCTAssertEqual(state.stages["package"], .warning)
        XCTAssertEqual(state.stages["verify"], .done)

        let outcome = state.finish(exitOk: true, exitCode: 0, stderr: "", cancelled: false)
        XCTAssertEqual(outcome.status, .warning)
        XCTAssertNil(outcome.error)
        XCTAssertEqual(state.targets.first { $0.id == "linux" }?.phase, .done)
        XCTAssertEqual(state.targets.first { $0.id == "android" }?.phase, .skipped)
        XCTAssertEqual(state.stages["sign"], .skipped)
    }

    func testCancelledFixture() throws {
        var state = try applyBuildFixture("cancelled")
        XCTAssertEqual(state.cachedMisses, 1)
        XCTAssertEqual(state.targets[0].phase, .probed)

        let outcome = state.finish(exitOk: false, exitCode: 15, stderr: "", cancelled: true)
        XCTAssertEqual(outcome.status, .cancelled)
        XCTAssertEqual(outcome.exitCode, 15)
        XCTAssertNil(outcome.error)
        XCTAssertEqual(state.targets[0].phase, .cancelled)
        XCTAssertEqual(state.stages["plan"], .done)
        XCTAssertEqual(state.stages["probe"], .done)
        XCTAssertEqual(state.stages["compile"], .cancelled)
        XCTAssertEqual(state.stages["bundle"], .cancelled)
        XCTAssertEqual(state.stages["package"], .cancelled)
        XCTAssertEqual(state.stages["sign"], .cancelled)
        XCTAssertEqual(state.stages["verify"], .cancelled)
    }

    // MARK: - Config validate fixture

    func testConfigValidateFixture() throws {
        let events = try fixtureEvents("config_validate")
        XCTAssertEqual(events.count, 2)

        // The state parser picks the last config_validate event.
        let last = try XCTUnwrap(ConfigValidation.fromEvents(events))
        XCTAssertFalse(last.valid)
        XCTAssertEqual(last.config, "/work/ws/polypack.toml")
        XCTAssertEqual(last.packageName, "")
        XCTAssertEqual(last.packageVersion, "")
        XCTAssertTrue(last.targets.isEmpty)
        XCTAssertEqual(last.errors.count, 1)
        XCTAssertEqual(last.errors[0].code, "polypack::E_WS_0002")
        XCTAssertTrue(last.errors[0].message.contains("apps/missing"))
        XCTAssertNotNil(last.errors[0].hint)
        XCTAssertTrue(last.workspaceMembers.isEmpty)

        let first = try XCTUnwrap(ConfigValidation.fromEvent(events[0]))
        XCTAssertTrue(first.valid)
        XCTAssertEqual(first.config, "/work/demo/polypack.toml")
        XCTAssertEqual(first.packageName, "polypack-app")
        XCTAssertEqual(first.packageVersion, "0.1.0")
        XCTAssertEqual(first.targets, [
            TargetReachability(id: "linux", reachable: true, reason: nil),
            TargetReachability(id: "web", reachable: true, reason: nil)
        ])
        XCTAssertTrue(first.errors.isEmpty)
        XCTAssertTrue(first.workspaceMembers.isEmpty)
    }

    // MARK: - Init fixture

    func testInitFixture() throws {
        let events = try fixtureEvents("init")
        let report = try XCTUnwrap(InitReport.fromEvents(events))
        XCTAssertEqual(report.target, "app")
        XCTAssertEqual(report.root, "/work/demo")
        XCTAssertEqual(report.packageName, "polypack-app")
        XCTAssertEqual(report.packageVersion, "0.1.0")
        XCTAssertEqual(report.files.count, 12)
        XCTAssertTrue(report.files.contains("polypack.toml"))
        XCTAssertTrue(report.files.contains("core/src/main.rs"))
        XCTAssertNil(InitReport.fromEvents([]))
    }
}
