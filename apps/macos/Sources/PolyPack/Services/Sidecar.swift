import Foundation

struct StreamOutcome {
    let success: Bool
    let exitCode: Int32
    let stderrTail: String
    let cancelled: Bool
    let truncated: Bool
}

struct OneShotOutput {
    let events: [JSONValue]
    let lines: [String]
    let stderrTail: String
    let exitCode: Int32
    let success: Bool
    let cancelled: Bool
    let truncated: Bool
}

final class SidecarStreamHandle {
    private let process: SidecarProcess
    let pid: Int32

    init(process: SidecarProcess) {
        self.process = process
        self.pid = process.pid
    }

    func cancel() {
        process.cancel()
    }
}

/// Single-entry cancellation box shared between the async task and the process.
final class SidecarCancelBox: @unchecked Sendable {
    private let lock = NSLock()
    private var process: SidecarProcess?
    private var cancelled = false
    private var finished = false

    func attach(_ process: SidecarProcess) {
        lock.lock()
        let shouldCancel = cancelled && !finished
        self.process = process
        lock.unlock()
        if shouldCancel { process.cancel() }
    }

    func cancel() {
        lock.lock()
        cancelled = true
        let current = process
        lock.unlock()
        current?.cancel()
    }

    func markFinished() {
        lock.lock()
        finished = true
        process = nil
        lock.unlock()
    }
}

private final class LineCollector: @unchecked Sendable {
    private let lock = NSLock()
    private var lines: [String] = []

    func append(_ line: String) {
        lock.lock()
        lines.append(line)
        lock.unlock()
    }

    func snapshot() -> [String] {
        lock.lock()
        defer { lock.unlock() }
        return lines
    }
}

/// Locates and runs the `polypack` CLI sidecar: argv arrays only (never a shell),
/// explicit environment, project-root cwd, JSONL stdout, 64 KiB stderr tail and
/// process-group cancellation.
struct Sidecar {
    static let stderrTailLimit = 64 * 1024
    static let oneShotLimit = 16 * 1024 * 1024
    static let streamStdoutLimit = 16 * 1024 * 1024
    static let defaultPath = "/usr/bin:/bin:/usr/sbin:/sbin"

    /// Minimal environment inherited from the app; everything else is dropped.
    static let envAllowlist: [String] = [
        "PATH", "HOME", "USER", "LOGNAME", "TMPDIR", "TMP", "TEMP",
        "LANG", "LC_ALL", "LC_MESSAGES", "LC_CTYPE", "__CF_USER_TEXT_ENCODING",
        "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"
    ]

    let path: URL

    init(path: URL) {
        self.path = path
    }

    // MARK: - Locate

    /// `POLYPACK_BIN` → bundle `Contents/Helpers/polypack` → executable sibling
    /// `../Helpers/polypack` → DEBUG-only repo `target/debug/polypack`.
    static func locate() throws -> Sidecar {
        let fm = FileManager.default
        let env = ProcessInfo.processInfo.environment
        if let raw = env["POLYPACK_BIN"] {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                let expanded = Platform.expandTildePath(trimmed)
                let url = URL(fileURLWithPath: expanded)
                if fm.isExecutableFile(atPath: url.path) {
                    return Sidecar(path: url)
                }
                throw ServiceError(
                    zh: "环境变量 POLYPACK_BIN 指向的 polypack 不存在或不可执行：\(expanded)",
                    en: "POLYPACK_BIN points to a missing or non-executable sidecar: \(expanded)"
                )
            }
        }
        var candidates: [URL] = []
        candidates.append(Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/polypack"))
        if let executable = Bundle.main.executableURL {
            let sibling = executable.deletingLastPathComponent()
                .appendingPathComponent("../Helpers/polypack")
                .standardizedFileURL
            candidates.append(sibling)
        }
        #if DEBUG
        candidates.append(contentsOf: devCandidates())
        #endif
        for candidate in candidates where fm.isExecutableFile(atPath: candidate.path) {
            return Sidecar(path: candidate)
        }
        throw ServiceError(
            zh: "未找到 polypack CLI。请设置环境变量 POLYPACK_BIN 指向二进制，或将其放在 App 包的 Contents/Helpers/polypack。",
            en: "polypack CLI not found. Set POLYPACK_BIN to the binary, or place it at Contents/Helpers/polypack inside the app bundle."
        )
    }

    #if DEBUG
    static func devCandidates() -> [URL] {
        var urls: [URL] = []
        var dir = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        for _ in 0..<8 {
            urls.append(dir.appendingPathComponent("target/debug/polypack"))
            let parent = dir.deletingLastPathComponent()
            if parent.path == dir.path { break }
            dir = parent
        }
        urls.append(AppResources.repoRootURL.appendingPathComponent("target/debug/polypack"))
        return urls
    }
    #endif

    static func validateCwd(_ cwd: URL) throws {
        var isDirectory: ObjCBool = false
        let exists = FileManager.default.fileExists(atPath: cwd.path, isDirectory: &isDirectory)
        guard exists, isDirectory.boolValue else {
            throw ServiceError(
                zh: "工作目录不存在或不是目录：\(cwd.path)",
                en: "Working directory does not exist or is not a directory: \(cwd.path)"
            )
        }
    }

    // MARK: - Environment

    /// Pure environment builder: allowlisted baseline + HOME + prepended extra
    /// PATH + non-secret settings overrides + task env (valid keys, no dangerous
    /// loader variables, secrets allowed for credential injection).
    static func buildEnvironment(
        baseline: [String: String],
        home: String,
        extraPath: [String],
        envOverrides: [String: String],
        taskEnv: [String: String]
    ) -> [String: String] {
        var result: [String: String] = [:]
        for key in envAllowlist {
            if let value = baseline[key] { result[key] = value }
        }
        let baseHome: String
        if let existing = result["HOME"], !existing.isEmpty {
            baseHome = existing
        } else {
            baseHome = home
            result["HOME"] = home
        }
        let basePath: String
        if let existing = result["PATH"], !existing.isEmpty {
            basePath = existing
        } else {
            basePath = defaultPath
            result["PATH"] = defaultPath
        }
        let extras = extraPath
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
            .map { ToolEnv.expandTilde($0, home: baseHome) }
        if !extras.isEmpty {
            let inherited = basePath.split(separator: ":", omittingEmptySubsequences: true).map(String.init)
            result["PATH"] = (extras + inherited).joined(separator: ":")
        }
        for (rawKey, value) in envOverrides {
            let key = rawKey.trimmingCharacters(in: .whitespacesAndNewlines)
            guard Settings.isAllowedEnvKey(key), !value.isEmpty else { continue }
            result[key] = ToolEnv.isToolPathKey(key) ? ToolEnv.expandTilde(value, home: baseHome) : value
        }
        for (rawKey, value) in taskEnv {
            let key = rawKey.trimmingCharacters(in: .whitespacesAndNewlines)
            guard Settings.isValidEnvKey(key), !Settings.isDangerousEnvKey(key), !value.isEmpty else { continue }
            result[key] = ToolEnv.isToolPathKey(key) ? ToolEnv.expandTilde(value, home: baseHome) : value
        }
        return result
    }

    static func envLines(_ map: [String: String]) -> [String] {
        map.map { "\($0.key)=\($0.value)" }.sorted()
    }

    static func makeArgs(_ args: [String], appendJson: Bool = true) -> [String] {
        if appendJson && !args.contains("--json") {
            return args + ["--json"]
        }
        return args
    }

    // MARK: - Streaming

    /// Start a long-running command; events and completion are delivered on the
    /// main queue in order.
    func stream(
        args: [String],
        cwd: URL,
        taskEnv: [String: String] = [:],
        extraPath: [String] = [],
        envOverrides: [String: String] = [:],
        onEvent: @escaping (JSONValue, String) -> Void,
        onFinish: @escaping (StreamOutcome) -> Void
    ) throws -> SidecarStreamHandle {
        try Sidecar.validateCwd(cwd)
        let envMap = Sidecar.buildEnvironment(
            baseline: ProcessInfo.processInfo.environment,
            home: NSHomeDirectory(),
            extraPath: extraPath,
            envOverrides: envOverrides,
            taskEnv: taskEnv
        )
        let argv = [path.path] + Sidecar.makeArgs(args, appendJson: true)
        do {
            let process = try SidecarProcess.spawn(
                argv: argv,
                env: Sidecar.envLines(envMap),
                cwd: cwd.path,
                stdoutLimit: Sidecar.streamStdoutLimit,
                stderrTailLimit: Sidecar.stderrTailLimit,
                onLine: { line in
                    guard let json = JSONValue(string: line) else { return }
                    DispatchQueue.main.async { onEvent(json, line) }
                },
                onFinish: { raw in
                    let outcome = StreamOutcome(
                        success: raw.exitCode == 0 && !raw.cancelled && !raw.truncated,
                        exitCode: raw.exitCode,
                        stderrTail: raw.stderrTail,
                        cancelled: raw.cancelled,
                        truncated: raw.truncated
                    )
                    DispatchQueue.main.async { onFinish(outcome) }
                }
            )
            return SidecarStreamHandle(process: process)
        } catch SidecarProcess.StartError.spawnFailed(let code) {
            throw ServiceError(
                zh: "无法启动 polypack（\(path.path)）：\(String(cString: strerror(code)))",
                en: "Failed to launch polypack (\(path.path)): \(String(cString: strerror(code)))"
            )
        }
    }

    // MARK: - One-shot

    /// Run a bounded one-shot command (`--json` appended unless disabled), parse
    /// JSONL events and honour Swift task cancellation.
    func runJSON(
        args: [String],
        cwd: URL,
        taskEnv: [String: String] = [:],
        extraPath: [String] = [],
        envOverrides: [String: String] = [:],
        appendJson: Bool = true
    ) async throws -> OneShotOutput {
        try Sidecar.validateCwd(cwd)
        let envMap = Sidecar.buildEnvironment(
            baseline: ProcessInfo.processInfo.environment,
            home: NSHomeDirectory(),
            extraPath: extraPath,
            envOverrides: envOverrides,
            taskEnv: taskEnv
        )
        let argv = [path.path] + Sidecar.makeArgs(args, appendJson: appendJson)
        let env = Sidecar.envLines(envMap)
        let cwdPath = cwd.path
        let binaryPath = path.path
        let box = SidecarCancelBox()
        let collector = LineCollector()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<OneShotOutput, Error>) in
                do {
                    let process = try SidecarProcess.spawn(
                        argv: argv,
                        env: env,
                        cwd: cwdPath,
                        stdoutLimit: Sidecar.oneShotLimit,
                        stderrTailLimit: Sidecar.stderrTailLimit,
                        onLine: { line in collector.append(line) },
                        onFinish: { raw in
                            box.markFinished()
                            let lines = collector.snapshot()
                            let events = lines.compactMap { JSONValue(string: $0) }
                            continuation.resume(returning: OneShotOutput(
                                events: events,
                                lines: lines,
                                stderrTail: raw.stderrTail,
                                exitCode: raw.exitCode,
                                success: raw.exitCode == 0 && !raw.cancelled && !raw.truncated,
                                cancelled: raw.cancelled,
                                truncated: raw.truncated
                            ))
                        }
                    )
                    box.attach(process)
                    if Task.isCancelled { box.cancel() }
                } catch {
                    let message: String
                    if case SidecarProcess.StartError.spawnFailed(let code) = error {
                        message = "\(String(cString: strerror(code))) (\(code))"
                    } else {
                        message = String(describing: error)
                    }
                    continuation.resume(throwing: ServiceError(
                        zh: "无法启动 polypack（\(binaryPath)）：\(message)",
                        en: "Failed to launch polypack (\(binaryPath)): \(message)"
                    ))
                }
            }
        } onCancel: {
            box.cancel()
        }
    }

    /// `polypack --version` → e.g. `polypack 2.0.2`, or nil on failure.
    func version() async -> String? {
        guard let output = try? await runJSON(
            args: ["--version"],
            cwd: URL(fileURLWithPath: "/"),
            appendJson: false
        ), output.success else { return nil }
        let text = output.lines.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
        return text.isEmpty ? nil : text
    }
}
