import Foundation

/// Build event stream state machine: folds `polypack build --json` events into
/// UI state and a terminal outcome, matching the Linux client's semantics
/// (`apps/shared/sidecar-protocol.md` §2.2–§2.5).

struct BuildUiState {
    var targetsPlanned: [String] = []
    var targetsExcluded: [String] = []
    var targets: [TargetState] = []
    var probesFound: [String] = []
    var probesMissing: [String] = []
    var cachedHits: Int = 0
    var cachedMisses: Int = 0
    var stages: [String: StageStatus] = [:]
    var warnings: [WarningItem] = []
    var artifacts: [ArtifactItem] = []
    var budgets: [BudgetInfo] = []
    var failed: Failure?
    var signed: [SignedItem] = []
    var verified: [VerifyResult] = []
    var published: [PublishedItem] = []
    var plugins: [PluginGrant] = []
    var logs: [String] = []
    var verifyFailures: Int = 0
    var outcome: BuildOutcome?
    private var compileBranchDone = false

    init() {
        for stage in BuildStage.order {
            stages[stage] = .pending
        }
    }

    // MARK: - Folding

    /// Parse one JSONL line and fold it; non-JSON lines are ignored.
    @discardableResult
    mutating func applyLine(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let value = JSONValue(string: trimmed) else { return false }
        apply(value)
        return true
    }

    /// Fold one event; unknown events are only logged.
    mutating func apply(_ event: JSONValue) {
        let name = event.nonEmpty("event") ?? ""
        logs.append(event.encoded(pretty: false))
        switch name {
        case "plugin_granted": onPluginGranted(event)
        case "planned": onPlanned(event)
        case "probed": onProbed(event)
        case "cached": onCached(event)
        case "compiled": onCompiled()
        case "ui_bundled": onUiBundled()
        case "packaged": onPackaged(event)
        case "budgeted": onBudgeted(event)
        case "signed": onSigned(event)
        case "verified": onVerified(event)
        case "published": onPublished(event)
        case "failed": onFailed(event)
        case "warning": onWarning(event)
        case "skipped": onSkipped(event)
        default: break
        }
    }

    private func activeIndices() -> [Int] {
        targets.indices.filter { !targets[$0].phase.isTerminal }
    }

    private mutating func advanceActive(_ phase: TargetPhase) {
        for index in activeIndices() {
            targets[index].advance(phase)
        }
    }

    private mutating func setStage(_ stage: String, _ status: StageStatus) {
        if stages[stage] == nil { stages[stage] = .pending }
        if let current = stages[stage], current != .failed && current != .warning {
            stages[stage] = status
        }
    }

    private mutating func markWarningStage(_ stage: String) {
        if stages[stage] == nil { stages[stage] = .pending }
        if stages[stage] != .failed {
            stages[stage] = .warning
        }
    }

    private mutating func onPluginGranted(_ event: JSONValue) {
        plugins.append(PluginGrant(
            plugin: event.nonEmpty("plugin") ?? "",
            fsRead: event.strings("fs_read"),
            fsWrite: event.strings("fs_write"),
            net: event.strings("net")
        ))
    }

    private mutating func onPlanned(_ event: JSONValue) {
        targetsPlanned = event.strings("targets")
        targetsExcluded = event.strings("excluded")
        targets = targetsPlanned.map { TargetState(id: $0) }
        setStage("plan", .done)
    }

    private mutating func onProbed(_ event: JSONValue) {
        probesFound = event.strings("found")
        probesMissing = event.strings("missing")
        setStage("probe", .done)
        advanceActive(.probed)
    }

    private mutating func onCached(_ event: JSONValue) {
        let hit = event.bool("hit", default: false)
        if hit { cachedHits += 1 } else { cachedMisses += 1 }
        let bundleBranch: Bool
        switch event.nonEmpty("branch") {
        case "compile": bundleBranch = false
        case "bundle": bundleBranch = true
        default: bundleBranch = compileBranchDone
        }
        let stage = bundleBranch ? "bundle" : "compile"
        if stages[stage] == .pending {
            setStage(stage, .running)
        }
        let indices: [Int]
        if let id = event.nonEmpty("target") {
            indices = targets.firstIndex { $0.id == id }.map { [$0] } ?? []
        } else {
            indices = activeIndices()
        }
        for index in indices {
            if bundleBranch {
                targets[index].bundleCached = hit
            } else {
                targets[index].compileCached = hit
            }
        }
    }

    private mutating func onCompiled() {
        compileBranchDone = true
        setStage("compile", .done)
        advanceActive(.compiled)
    }

    private mutating func onUiBundled() {
        setStage("bundle", .done)
        advanceActive(.uiBundled)
    }

    private mutating func onPackaged(_ event: JSONValue) {
        let format = event.nonEmpty("format") ?? ""
        let bytes = event.uint64("bytes", default: 0)
        let path = event.nonEmpty("path")
        let explicit = event.nonEmpty("target").flatMap { id in targets.firstIndex { $0.id == id } }
        let active = activeIndices()
        let index: Int? = explicit
            ?? active.first { targets[$0].format == nil }
            ?? targets.firstIndex { $0.format == nil }
        let targetId: String
        if let i = index {
            if targets[i].phase == .skipped {
                targets[i].skippedReason = nil
                targets[i].phase = .packaged
            } else {
                targets[i].advance(.packaged)
            }
            targets[i].format = format
            targets[i].bytes = bytes
            targetId = targets[i].id
        } else {
            targetId = ""
        }
        artifacts.append(ArtifactItem(target: targetId, format: format, bytes: bytes, path: path))
        if stages["package"] == .pending {
            setStage("package", .running)
        }
        let allPackaged = !targets.isEmpty && targets
            .filter { $0.phase != .skipped && $0.phase != .failed && $0.phase != .cancelled }
            .allSatisfy { $0.format != nil }
        if allPackaged {
            setStage("package", .done)
        }
    }

    private mutating func onBudgeted(_ event: JSONValue) {
        let info = BudgetInfo(
            target: event.nonEmpty("target") ?? "",
            format: event.nonEmpty("format") ?? "",
            bytes: event.uint64("bytes", default: 0),
            limit: event.uint64("limit", default: 0),
            policy: event.nonEmpty("policy") ?? "",
            code: event.nonEmpty("code")
        )
        if let index = targets.firstIndex(where: { $0.id == info.target }) {
            targets[index].budget = info
        }
        budgets.append(info)
        if info.exceeded {
            markWarningStage("package")
        }
    }

    private mutating func onSigned(_ event: JSONValue) {
        let profile = event.nonEmpty("profile") ?? ""
        let explicit = event.nonEmpty("target").flatMap { id in targets.firstIndex { $0.id == id } }
        let index = explicit ?? activeIndices().first { targets[$0].signedProfile == nil }
        let targetId: String
        if let i = index {
            targets[i].signedProfile = profile
            if !targets[i].phase.isTerminal {
                targets[i].advance(.signed)
            }
            targetId = targets[i].id
        } else {
            targetId = ""
        }
        signed.append(SignedItem(target: targetId, profile: profile))
        setStage("sign", .done)
    }

    private mutating func onVerified(_ event: JSONValue) {
        let result = VerifyResult(
            checker: event.nonEmpty("checker") ?? "",
            ok: event.bool("ok", default: false)
        )
        verified.append(result)
        let explicit = event.nonEmpty("target").flatMap { id in targets.firstIndex { $0.id == id } }
        let indices = explicit.map { [$0] } ?? activeIndices()
        for index in indices {
            targets[index].verifyResults.append(result)
            if result.ok && !targets[index].phase.isTerminal {
                targets[index].advance(.verified)
            }
        }
        if result.ok {
            setStage("verify", .done)
        } else {
            verifyFailures += 1
            markWarningStage("verify")
        }
    }

    private mutating func onPublished(_ event: JSONValue) {
        published.append(PublishedItem(
            channel: event.nonEmpty("channel") ?? "",
            submission: event.nonEmpty("submission") ?? ""
        ))
    }

    private mutating func onFailed(_ event: JSONValue) {
        let failure = Failure(
            stage: event.nonEmpty("stage") ?? "",
            code: event.nonEmpty("code"),
            hint: event.nonEmpty("hint"),
            message: event.nonEmpty("message") ?? ""
        )
        failed = failure
        if !failure.stage.isEmpty {
            stages[failure.stage] = .failed
        }
        let explicit = event.nonEmpty("target").flatMap { id in targets.firstIndex { $0.id == id } }
        let indices = explicit.map { [$0] } ?? activeIndices()
        for index in indices {
            targets[index].phase = .failed
            targets[index].failure = failure
        }
    }

    private mutating func onWarning(_ event: JSONValue) {
        let stage = event.nonEmpty("stage") ?? ""
        let message = event.nonEmpty("message") ?? ""
        var skippedTarget: String?
        if let id = BuildUiState.skipTargetForMessage(message, planned: targetsPlanned),
           let index = targets.firstIndex(where: { $0.id == id }) {
            if !targets[index].phase.isTerminal && !targets[index].hasOutput {
                targets[index].skippedReason = message
                targets[index].phase = .skipped
                skippedTarget = id
            }
        }
        warnings.append(WarningItem(stage: stage, message: message, skippedTarget: skippedTarget))
        markWarningStage(stage)
    }

    private mutating func onSkipped(_ event: JSONValue) {
        let stage = event.nonEmpty("stage") ?? ""
        let targetId = event.nonEmpty("target") ?? ""
        let reason = event.nonEmpty("reason") ?? ""
        if let index = targets.firstIndex(where: { $0.id == targetId }) {
            if !targets[index].phase.isTerminal && !targets[index].hasOutput {
                targets[index].skippedReason = reason
                targets[index].phase = .skipped
            }
        }
        if !stage.isEmpty {
            markWarningStage(stage)
        }
    }

    // MARK: - Finish

    /// Converge the terminal state from exit status / cancellation / stderr.
    @discardableResult
    mutating func finish(exitOk: Bool, exitCode: Int32?, stderr: String, cancelled: Bool) -> BuildOutcome {
        let stderrTail = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        let result: BuildOutcome
        if cancelled {
            for index in activeIndices() where targets[index].phase < .done {
                targets[index].phase = .cancelled
            }
            for stage in Array(stages.keys) where stages[stage] == .running || stages[stage] == .pending {
                stages[stage] = .cancelled
            }
            result = BuildOutcome(status: .cancelled, exitCode: exitCode, error: nil, stderrTail: stderrTail)
        } else if var failure = failed {
            if let diag = ErrorCodes.parseStderrDiagnostic(stderr) {
                if failure.code == nil { failure.code = diag.code }
                if failure.message.isEmpty { failure.message = diag.message }
            }
            if failure.message.isEmpty {
                failure.message = failure.hint ?? ""
            }
            failed = failure
            if !failure.stage.isEmpty {
                stages[failure.stage] = .failed
            }
            for index in activeIndices() {
                targets[index].phase = .failed
                targets[index].failure = failure
            }
            result = BuildOutcome(status: .failed, exitCode: exitCode, error: failure, stderrTail: stderrTail)
        } else if exitOk {
            for stage in BuildStage.order {
                switch stages[stage] {
                case .pending?: stages[stage] = .skipped
                case .running?: stages[stage] = .done
                default: break
                }
            }
            for index in activeIndices() {
                targets[index].advance(.done)
            }
            let hasWarnings = !warnings.isEmpty
                || targets.contains { $0.phase == .skipped }
                || budgets.contains { $0.exceeded }
                || verifyFailures > 0
            result = BuildOutcome(
                status: hasWarnings ? .warning : .done,
                exitCode: exitCode,
                error: nil,
                stderrTail: stderrTail
            )
        } else {
            let runningStage = stages.keys.sorted().reversed().first { stages[$0] == .running } ?? "unknown"
            let failure = BuildUiState.synthesizeFailure(stage: runningStage, exitCode: exitCode, stderr: stderrTail)
            failed = failure
            if !failure.stage.isEmpty && failure.stage != "unknown" {
                stages[failure.stage] = .failed
            }
            for index in activeIndices() {
                targets[index].phase = .failed
                targets[index].failure = failure
            }
            result = BuildOutcome(status: .failed, exitCode: exitCode, error: failure, stderrTail: stderrTail)
        }
        outcome = result
        return result
    }

    // MARK: - Helpers

    static func synthesizeFailure(stage: String, exitCode: Int32?, stderr: String) -> Failure {
        if let diag = ErrorCodes.parseStderrDiagnostic(stderr) {
            return Failure(stage: stage, code: diag.code, hint: nil, message: diag.message)
        }
        let tail = stderr
            .split(whereSeparator: \.isNewline)
            .reversed()
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .first { !$0.isEmpty } ?? ""
        let message: String
        if tail.isEmpty {
            if let code = exitCode {
                message = "进程异常退出（退出码 \(code)）"
            } else {
                message = "进程被信号终止"
            }
        } else {
            message = String(tail)
        }
        return Failure(stage: stage, code: nil, hint: nil, message: message)
    }

    static func skipTargetForMessage(_ message: String, planned: [String]) -> String? {
        for id in planned {
            let prefixes = [
                "目标 \(id) 未打包：",
                "目标 \(id) 未签名：",
                "目标 \(id) 未校验：",
                "目标 \(id) 的这些校验器未接入："
            ]
            if prefixes.contains(where: { message.hasPrefix($0) }) {
                return id
            }
        }
        return nil
    }
}
