import SwiftUI
import AppKit
import UniformTypeIdentifiers

func stateIcon(_ state: TaskRunState) -> String {
    switch state {
    case .queued: return "clock"
    case .running: return "arrow.triangle.2.circlepath"
    case .succeeded: return "checkmark.circle.fill"
    case .warning: return "exclamationmark.triangle.fill"
    case .failed: return "xmark.octagon.fill"
    case .cancelled: return "slash.circle"
    }
}

func stateColor(_ state: TaskRunState) -> Color {
    switch state {
    case .queued: return .secondary
    case .running: return Brand.cyan
    case .succeeded: return Brand.green
    case .warning: return Brand.amber
    case .failed: return Brand.rose
    case .cancelled: return .secondary
    }
}

func historyStatusKey(_ status: String) -> String {
    switch status {
    case "success": return "state.succeeded"
    case "warning": return "state.warning"
    case "failed": return "state.failed"
    case "cancelled": return "state.cancelled"
    case "skipped": return "state.skipped"
    default: return "state.idle"
    }
}

func historyStatusIcon(_ status: String) -> String {
    switch status {
    case "success": return "checkmark.circle.fill"
    case "warning": return "exclamationmark.triangle.fill"
    case "failed": return "xmark.octagon.fill"
    case "cancelled": return "slash.circle"
    case "skipped": return "minus.circle"
    default: return "circle"
    }
}

func historyStatusColor(_ status: String) -> Color {
    switch status {
    case "success": return Brand.green
    case "warning": return Brand.amber
    case "failed": return Brand.rose
    default: return .secondary
    }
}

struct PageScaffold<Content: View>: View {
    let title: String
    var subtitle: String? = nil
    private let content: () -> Content

    init(title: String, subtitle: String? = nil, @ViewBuilder content: @escaping () -> Content) {
        self.title = title
        self.subtitle = subtitle
        self.content = content
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(title).font(.title2.bold())
                    if let subtitle = subtitle, !subtitle.isEmpty {
                        Text(subtitle)
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                content()
            }
            .padding(20)
            .frame(maxWidth: 1100, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct IndexedLogLine: Identifiable {
    let id: Int
    let text: String
}

struct LogPane: View {
    let lines: [String]
    var maxHeight: CGFloat = 220
    var emptyText: String = ""

    private var indexed: [IndexedLogLine] {
        lines.enumerated().map { IndexedLogLine(id: $0.offset, text: $0.element) }
    }

    var body: some View {
        Group {
            if lines.isEmpty {
                Text(emptyText)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(10)
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 1) {
                            ForEach(indexed) { item in
                                Text(item.text)
                                    .font(.system(.caption, design: .monospaced))
                                    .textSelection(.enabled)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .id(item.id)
                            }
                        }
                        .padding(8)
                    }
                    .frame(minHeight: 60, maxHeight: maxHeight)
                    .onChange(of: lines.count) { _ in
                        if let last = indexed.last {
                            proxy.scrollTo(last.id, anchor: .bottom)
                        }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color(nsColor: .separatorColor).opacity(0.5), lineWidth: 1))
    }
}

/// Shared output card for one-shot commands run through `AppModel.runCommand`.
struct RunnerPanel: View {
    @EnvironmentObject private var app: AppModel
    var onCancel: (() -> Void)? = nil
    var onDismiss: (() -> Void)? = nil

    private var runner: CommandRunnerState { app.runner }

    private var isVisible: Bool {
        runner.running || runner.status != nil || runner.error != nil || !runner.title.isEmpty || !runner.lines.isEmpty
    }

    var body: some View {
        if isVisible {
            Card {
                HStack(spacing: 8) {
                    if runner.running {
                        ProgressView().controlSize(.small)
                    }
                    Text(runner.title.isEmpty ? "polypack" : runner.title).font(.headline)
                    if let status = runner.status {
                        let state = TaskRunState.from(status)
                        StatusBadge(text: app.stateLabel(state), systemImage: stateIcon(state), color: stateColor(state))
                    } else if runner.running {
                        StatusBadge(text: app.t("state.running"), systemImage: "arrow.triangle.2.circlepath", color: Brand.cyan)
                    }
                    Spacer()
                    if runner.running {
                        Button(app.t("common.cancel")) {
                            if let onCancel = onCancel {
                                onCancel()
                            } else {
                                app.cancelRunner()
                            }
                        }
                    } else if isVisible {
                        Button(app.t("common.close")) {
                            if let onDismiss = onDismiss {
                                onDismiss()
                            } else {
                                app.dismissRunner()
                            }
                        }
                    }
                }
                if let error = runner.error {
                    ErrorCard(problem: error)
                }
                if let exitCode = runner.exitCode, runner.status == .failed, runner.error == nil {
                    InlineNotice(text: "exit code \(exitCode)", tone: .danger)
                }
                LogPane(
                    lines: runner.lines,
                    maxHeight: 260,
                    emptyText: runner.running ? app.t("build.running") : app.t("state.idle")
                )
                HStack {
                    Button(app.t("app.copy_logs", zh: "复制日志", en: "Copy log")) {
                        app.copyToPasteboard(runner.lines.joined(separator: "\n"))
                    }
                    if !runner.stderrTail.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Button(app.t("app.copy_stderr", zh: "复制 stderr", en: "Copy stderr")) {
                            app.copyToPasteboard(runner.stderrTail)
                        }
                    }
                    Spacer()
                }
                .controlSize(.small)
            }
        }
    }
}

enum FileDialogs {
    static func chooseFolder(title: String, start: URL? = nil) -> URL? {
        let panel = NSOpenPanel()
        panel.title = title
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.canCreateDirectories = true
        if let start = start {
            panel.directoryURL = start
        }
        return panel.runModal() == .OK ? panel.url : nil
    }

    static func chooseFile(title: String, start: URL? = nil, extensions: [String]? = nil) -> URL? {
        let panel = NSOpenPanel()
        panel.title = title
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        if let start = start {
            panel.directoryURL = start
        }
        if let extensions = extensions {
            let types = extensions.compactMap { UTType(filenameExtension: $0) }
            if !types.isEmpty {
                panel.allowedContentTypes = types
            }
        }
        return panel.runModal() == .OK ? panel.url : nil
    }

    static func saveFile(title: String, defaultName: String, start: URL? = nil) -> URL? {
        let panel = NSSavePanel()
        panel.title = title
        panel.nameFieldStringValue = defaultName
        panel.canCreateDirectories = true
        if let start = start {
            panel.directoryURL = start
        }
        return panel.runModal() == .OK ? panel.url : nil
    }
}

struct WindowConfigurator: NSViewRepresentable {
    let onWindow: (NSWindow) -> Void

    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async {
            if let window = view.window {
                onWindow(window)
            }
        }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {}
}
