import Foundation

/// `polypack verify` state: argument builder, event fold, terminal outcome and
/// SBOM directory resolution. Mirrors `apps/linux/src/verify.rs`.

enum VerifyScope: Equatable {
    case single
    case workspace
    case member(String)
}

struct VerifyOptions: Equatable {
    var reproducible = false
    var allowSkipped = false
    var sbom = false
}

struct CheckResult: Equatable {
    var checker: String
    var ok: Bool

    var isSbom: Bool { checker.hasPrefix("sbom-") }
}

struct ReproResult: Equatable {
    var target: String
    var format: String
    var kind: String
    var digest: String?
    var files: [String]
    var mismatches: [String]
    var matched: Bool
}

enum VerifyVerdict: Equatable {
    case passed, failed, skipped, pending
}

struct TargetVerifyState: Equatable {
    var id: String
    var checks: [CheckResult] = []
    var skippedReasons: [String] = []
    var repro: [ReproResult] = []
    var failure: Failure?

    var verdict: VerifyVerdict {
        let failed = failure != nil
            || checks.contains { !$0.ok }
            || repro.contains { !$0.matched }
        if failed { return .failed }
        if !checks.isEmpty { return .passed }
        if !skippedReasons.isEmpty { return .skipped }
        return .pending
    }

    var hasSbom: Bool { checks.contains { $0.isSbom } }
}

struct VerifyOutcome: Equatable {
    var status: TaskStatus
    var exitCode: Int32?
    var error: Failure?
    var stderrTail: String
}

struct VerifyUiState {
    var targets: [TargetVerifyState] = []
    var warnings: [String] = []
    var sbomNotes: [String] = []
    var failure: Failure?
    var logs: [String] = []
    var outcome: VerifyOutcome?

    // MARK: - Folding

    @discardableResult
    mutating func applyLine(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let value = JSONValue(string: trimmed) else { return false }
        apply(value)
        return true
    }

    mutating func apply(_ event: JSONValue) {
        let name = event.nonEmpty("event") ?? ""
        logs.append(event.encoded(pretty: false))
        switch name {
        case "verified": onVerified(event)
        case "skipped": onSkipped(event)
        case "warning": onWarning(event)
        case "verify-reproducible": onReproducible(event)
        case "failed": onFailed(event)
        default: break
        }
    }

    private mutating func ensureTarget(_ id: String) -> Int {
        if let index = targets.firstIndex(where: { $0.id == id }) { return index }
        targets.append(TargetVerifyState(id: id))
        return targets.count - 1
    }

    private func targetIdFor(_ event: JSONValue) -> String {
        if let id = event.nonEmpty("target") { return id }
        if targets.count == 1 { return targets[0].id }
        return ""
    }

    private mutating func onVerified(_ event: JSONValue) {
        let target = targetIdFor(event)
        let checker = event.nonEmpty("checker") ?? ""
        let ok = event.bool("ok", default: false)
        let index = ensureTarget(target)
        targets[index].checks.append(CheckResult(checker: checker, ok: ok))
    }

    private mutating func onSkipped(_ event: JSONValue) {
        if let stage = event.nonEmpty("stage"), stage != "verify" { return }
        let target = targetIdFor(event)
        let reason = event.nonEmpty("reason") ?? ""
        let index = ensureTarget(target)
        if !reason.isEmpty && !targets[index].skippedReasons.contains(reason) {
            targets[index].skippedReasons.append(reason)
        }
    }

    private mutating func onWarning(_ event: JSONValue) {
        let message = event.nonEmpty("message") ?? ""
        if message.isEmpty { return }
        if message.contains("SBOM") {
            if !sbomNotes.contains(message) { sbomNotes.append(message) }
        } else if !warnings.contains(message) {
            warnings.append(message)
        }
    }

    private mutating func onReproducible(_ event: JSONValue) {
        let target = targetIdFor(event)
        let result = ReproResult(
            target: target,
            format: event.nonEmpty("format") ?? "",
            kind: event.nonEmpty("kind") ?? "",
            digest: event.nonEmpty("digest"),
            files: event.strings("files"),
            mismatches: event.strings("mismatches"),
            matched: event.bool("match", default: false)
        )
        let index = ensureTarget(target)
        targets[index].repro.append(result)
    }

    private mutating func onFailed(_ event: JSONValue) {
        let failure = Failure(
            stage: event.nonEmpty("stage") ?? "verify",
            code: event.nonEmpty("code"),
            hint: event.nonEmpty("hint"),
            message: event.nonEmpty("message") ?? ""
        )
        self.failure = failure
        if let target = event.nonEmpty("target") {
            let index = ensureTarget(target)
            targets[index].failure = failure
        }
    }

    // MARK: - Finish

    @discardableResult
    mutating func finish(exitOk: Bool, exitCode: Int32?, stderr: String, cancelled: Bool) -> VerifyOutcome {
        let stderrTail = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        let result: VerifyOutcome
        if cancelled {
            result = VerifyOutcome(status: .cancelled, exitCode: exitCode, error: nil, stderrTail: stderrTail)
        } else if var failure = self.failure {
            if let diag = ErrorCodes.parseStderrDiagnostic(stderr) {
                if failure.code == nil { failure.code = diag.code }
                if failure.message.isEmpty { failure.message = diag.message }
            }
            if failure.message.isEmpty {
                failure.message = failure.hint ?? ""
            }
            self.failure = failure
            result = VerifyOutcome(status: .failed, exitCode: exitCode, error: failure, stderrTail: stderrTail)
        } else if exitOk {
            let hasWarnings = !warnings.isEmpty
                || !sbomNotes.isEmpty
                || targets.contains { $0.verdict == .skipped || $0.verdict == .failed }
            result = VerifyOutcome(
                status: hasWarnings ? .warning : .done,
                exitCode: exitCode,
                error: nil,
                stderrTail: stderrTail
            )
        } else {
            let failure = VerifyUiState.synthesizeFailure(exitCode: exitCode, stderr: stderrTail)
            self.failure = failure
            result = VerifyOutcome(status: .failed, exitCode: exitCode, error: failure, stderrTail: stderrTail)
        }
        outcome = result
        return result
    }

    static func synthesizeFailure(exitCode: Int32?, stderr: String) -> Failure {
        if let diag = ErrorCodes.parseStderrDiagnostic(stderr) {
            return Failure(stage: "verify", code: diag.code, hint: nil, message: diag.message)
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
        return Failure(stage: "verify", code: nil, hint: nil, message: message)
    }
}

// MARK: - Argument builder & paths

extension VerifyScope {
    /// Workspace member declaration (`apps/demo/`) → member id (`demo`).
    static func memberId(_ member: String) -> String {
        let trimmed = member.trimmingCharacters(in: .whitespacesAndNewlines)
        var value = trimmed
        while value.hasSuffix("/") && value.count > 1 { value.removeLast() }
        let last = (value as NSString).lastPathComponent
        return last.isEmpty ? value : last
    }
}

enum VerifyArgs {
    /// `polypack verify` argv (without the auto-appended `--json`).
    static func build(config: String, scope: VerifyScope, targets: [String], options: VerifyOptions) -> [String] {
        var args = ["verify", "--config", config]
        switch scope {
        case .single:
            for id in targets {
                args.append("--target")
                args.append(id)
            }
        case .workspace:
            args.append("--workspace")
        case .member(let id):
            args.append("--app")
            args.append(id)
        }
        if options.reproducible { args.append("--reproducible") }
        if options.allowSkipped { args.append("--allow-skipped") }
        if options.sbom { args.append("--sbom") }
        return args
    }
}

enum SbomPaths {
    static func root(_ root: URL) -> URL {
        root.appendingPathComponent(".polypack", isDirectory: true).appendingPathComponent("sbom", isDirectory: true)
    }

    static func dir(root: URL, target: String) -> URL {
        SbomPaths.root(root).appendingPathComponent(target, isDirectory: true)
    }

    /// Directory for the "Open SBOM" action: single app → `.polypack/sbom`,
    /// workspace → generated target dirs (or their common ancestor).
    static func outputDir(root: URL, workspaceMembers: [String], targets: [String]) -> URL? {
        guard !targets.isEmpty else { return nil }
        if workspaceMembers.isEmpty { return SbomPaths.root(root) }
        var found: [URL] = []
        for base in Workspace.memberDirs(root: root, members: workspaceMembers) {
            for target in targets {
                let dir = base.appendingPathComponent(".polypack", isDirectory: true)
                    .appendingPathComponent("sbom", isDirectory: true)
                    .appendingPathComponent(target, isDirectory: true)
                var isDir: ObjCBool = false
                if FileManager.default.fileExists(atPath: dir.path, isDirectory: &isDir), isDir.boolValue, !found.contains(dir) {
                    found.append(dir)
                }
            }
        }
        if found.isEmpty { return root }
        if found.count == 1 { return found[0] }
        return SbomPaths.commonAncestor(found) ?? root
    }

    static func commonAncestor(_ paths: [URL]) -> URL? {
        guard var prefix = paths.first?.standardizedFileURL.pathComponents else { return nil }
        for path in paths.dropFirst() {
            let components = path.standardizedFileURL.pathComponents
            let keep = zip(prefix, components).prefix { $0.0 == $0.1 }.count
            prefix = Array(prefix.prefix(keep))
        }
        guard !prefix.isEmpty else { return nil }
        return URL(fileURLWithPath: NSString.path(withComponents: prefix))
    }
}
