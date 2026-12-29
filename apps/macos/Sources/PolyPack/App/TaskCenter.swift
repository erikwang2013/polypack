import Foundation
import AppKit

enum TaskRunState: String, Equatable {
    case queued, running, succeeded, warning, failed, cancelled

    var labelKey: String {
        switch self {
        case .queued: return "state.queued"
        case .running: return "state.running"
        case .succeeded: return "state.succeeded"
        case .warning: return "state.warning"
        case .failed: return "state.failed"
        case .cancelled: return "state.cancelled"
        }
    }

    static func from(_ status: TaskStatus) -> TaskRunState {
        switch status {
        case .done: return .succeeded
        case .warning: return .warning
        case .failed: return .failed
        case .cancelled: return .cancelled
        }
    }
}

struct ActiveTask: Identifiable, Equatable {
    let id: UUID
    var title: String
    var state: TaskRunState
    var detail: String
    var startedAt: Date
    var logLines: [String]
    var cancelRequested: Bool
}

struct TaskLogEntry: Identifiable, Equatable {
    let id = UUID()
    let time: Date
    let text: String
}

/// One long-running sidecar task at a time plus a redacted application log ring.
/// Every state change happens on the main thread (sidecar callbacks are delivered
/// on the main queue and runner code hops back with `DispatchQueue.main.async`).
final class TaskCenter: ObservableObject {
    static let maxLogLines = 4000
    static let maxTaskLogLines = 400

    @Published private(set) var active: ActiveTask?
    @Published private(set) var logLines: [TaskLogEntry] = []
    /// One-shot hint shown in the task dock after a crash or mid-task quit.
    @Published private(set) var startupNotice: String?
    private var cancelHandler: (() -> Void)?

    var isRunning: Bool {
        guard let active = active else { return false }
        return active.state == .running || active.state == .queued
    }

    func setStartupNotice(_ text: String?) {
        startupNotice = text
    }

    func begin(title: String, detail: String = "", cancel: @escaping () -> Void) {
        startupNotice = nil
        active = ActiveTask(
            id: UUID(),
            title: title,
            state: .running,
            detail: detail,
            startedAt: Date(),
            logLines: [],
            cancelRequested: false
        )
        cancelHandler = cancel
        appendLog("[start] \(title)")
    }

    func setDetail(_ text: String) {
        guard active != nil, active?.detail != text else { return }
        active?.detail = text
    }

    /// Append one line to the task dock log and the global redacted log ring.
    func appendLog(_ rawLine: String) {
        let line = Redact.scrubSecrets(rawLine)
        if active != nil {
            active?.logLines.append(line)
            if let count = active?.logLines.count, count > TaskCenter.maxTaskLogLines {
                active?.logLines.removeFirst(count - TaskCenter.maxTaskLogLines)
            }
        }
        logLines.append(TaskLogEntry(time: Date(), text: line))
        if logLines.count > TaskCenter.maxLogLines {
            logLines.removeFirst(logLines.count - TaskCenter.maxLogLines)
        }
    }

    func cancel() {
        guard isRunning, active?.cancelRequested == false else { return }
        active?.cancelRequested = true
        appendLog("[cancel] requested for \(active?.title ?? "")")
        cancelHandler?()
    }

    func finish(state: TaskRunState, detail: String = "") {
        guard active != nil else { return }
        active?.state = state
        active?.cancelRequested = false
        if !detail.isEmpty { active?.detail = detail }
        cancelHandler = nil
        appendLog("[\(state.rawValue)] \(active?.title ?? "")")
    }

    func dismiss() {
        guard !isRunning else { return }
        active = nil
    }

    func clearLogs() {
        logLines.removeAll()
    }

    // MARK: - Log file

    var logDirectoryURL: URL {
        let base = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library")
        return base.appendingPathComponent("Logs", isDirectory: true).appendingPathComponent("PolyPack", isDirectory: true)
    }

    var logFileURL: URL {
        logDirectoryURL.appendingPathComponent("app.log")
    }

    func logText() -> String {
        logLines.map { $0.text }.joined(separator: "\n")
    }

    /// Write the redacted ring to `~/Library/Logs/PolyPack/app.log`.
    @discardableResult
    func flushLogFile() -> URL? {
        let text = logText() + (logLines.isEmpty ? "" : "\n")
        do {
            try AtomicFile.write(Data(text.utf8), to: logFileURL, mode: 0o600)
            return logFileURL
        } catch {
            return nil
        }
    }

    func openLogFolder() {
        let fm = FileManager.default
        try? fm.createDirectory(at: logDirectoryURL, withIntermediateDirectories: true)
        if !fm.fileExists(atPath: logFileURL.path) {
            _ = flushLogFile()
        }
        NSWorkspace.shared.open(logDirectoryURL)
    }
}
