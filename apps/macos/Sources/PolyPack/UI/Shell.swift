import SwiftUI

struct SidebarView: View {
    @EnvironmentObject private var app: AppModel

    private var selection: Binding<AppPage?> {
        Binding<AppPage?>(
            get: { app.page },
            set: { newValue in
                if let newValue = newValue {
                    app.page = newValue
                }
            }
        )
    }

    var body: some View {
        List(selection: selection) {
            ForEach(NavSection.allCases) { section in
                Section {
                    ForEach(section.pages) { page in
                        Label(app.t(page.titleKey), systemImage: page.icon)
                            .tag(page)
                    }
                } header: {
                    Text(app.t(section.titleKey))
                }
            }
        }
        .listStyle(.sidebar)
    }
}

struct HeaderBar: View {
    @EnvironmentObject private var app: AppModel

    private var projectTitle: String {
        guard let project = app.project else { return app.t("project.no_project") }
        if !project.summary.packageName.isEmpty { return project.summary.packageName }
        return project.root.lastPathComponent
    }

    var body: some View {
        HStack(spacing: 10) {
            Menu {
                Button(app.t("header.open_project")) { app.openProjectPanel() }
                Button(app.t("header.open_config_file")) { app.openConfigPanel() }
                Button(app.t("new_project.create")) { app.showNewProjectSheet = true }
                if !app.settings.recentProjects.isEmpty {
                    Divider()
                    Menu(app.t("home.recent_projects")) {
                        ForEach(app.settings.recentProjects, id: \.self) { entry in
                            Button(entry.path) { app.openRecent(entry) }
                        }
                    }
                }
                if app.project != nil {
                    Divider()
                    Button(app.t("common.open_config")) { app.openProjectConfigInEditor() }
                }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: app.project == nil ? "folder.badge.questionmark" : "folder")
                        .foregroundStyle(app.project == nil ? Color.secondary : Brand.cyan)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(projectTitle).font(.headline).lineLimit(1)
                        if let project = app.project {
                            Text(project.configPath.path)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        } else {
                            Text(app.t("project.no_project_hint"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Image(systemName: "chevron.down").font(.caption).foregroundStyle(.secondary)
                }
            }
            .menuStyle(.borderlessButton)
            .fixedSize(horizontal: false, vertical: true)

            if let project = app.project {
                StatusBadge(
                    text: project.summary.isWorkspace ? app.t("project.workspace") : app.t("project.kind"),
                    systemImage: project.summary.isWorkspace ? "square.stack.3d.up" : "shippingbox",
                    color: .secondary
                )
            }

            Spacer()

            if app.sidecarError != nil {
                StatusBadge(
                    text: app.t("app.sidecar_missing", zh: "未找到 CLI", en: "CLI missing"),
                    systemImage: "exclamationmark.triangle.fill",
                    color: Brand.rose
                )
            }
            Button {
                app.showNewProjectSheet = true
            } label: {
                Label(app.t("new_project.create"), systemImage: "plus")
            }
            .controlSize(.small)
            Button {
                app.openProjectPanel()
            } label: {
                Label(app.t("header.open_project"), systemImage: "folder")
            }
            .controlSize(.small)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .background(.bar)
    }
}

struct TaskDock: View {
    @EnvironmentObject private var app: AppModel
    @EnvironmentObject private var tasks: TaskCenter
    @State private var expanded = false

    private var expandedLines: [String] {
        if let active = tasks.active {
            return active.logLines
        }
        return tasks.logLines.suffix(300).map { $0.text }
    }

    var body: some View {
        VStack(spacing: 0) {
            if expanded {
                expandedLogs
            }
            bar
        }
        .background(.bar)
    }

    private var bar: some View {
        HStack(spacing: 10) {
            if let active = tasks.active {
                if tasks.isRunning && !active.cancelRequested {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: stateIcon(active.state)).foregroundStyle(stateColor(active.state))
                }
                Text(active.title).font(.callout.weight(.medium)).lineLimit(1)
                StatusBadge(text: app.stateLabel(active.state), systemImage: stateIcon(active.state), color: stateColor(active.state))
                if !active.detail.isEmpty {
                    Text(active.detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer()
                if tasks.isRunning {
                    if active.cancelRequested {
                        Text(app.t("app.cancelling", zh: "正在取消…", en: "Cancelling…"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        Button(app.t("common.cancel")) { tasks.cancel() }.controlSize(.small)
                    }
                } else {
                    Button(app.t("common.close")) { tasks.dismiss() }.controlSize(.small)
                }
            } else if let notice = tasks.startupNotice {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Brand.amber)
                Text(notice).font(.callout).lineLimit(1)
                Spacer()
                Button(app.t("common.close")) { tasks.setStartupNotice(nil) }.controlSize(.small)
            } else {
                Image(systemName: "checkmark.circle").foregroundStyle(.secondary)
                Text(app.t("app.no_active_task", zh: "没有正在运行的任务", en: "No active task"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Spacer()
            }
            Button {
                expanded.toggle()
            } label: {
                Image(systemName: expanded ? "chevron.down" : "chevron.up")
            }
            .buttonStyle(.borderless)
            .help(app.t("app.task_logs", zh: "任务日志", en: "Task log"))
        }
        .padding(.horizontal, 14)
        .frame(height: 44)
    }

    private var expandedLogs: some View {
        VStack(spacing: 0) {
            HStack {
                Text(tasks.active?.title ?? app.t("app.task_logs", zh: "任务日志", en: "Task log"))
                    .font(.caption.weight(.medium))
                Spacer()
                Button(app.t("app.copy_logs", zh: "复制日志", en: "Copy log")) {
                    let text = tasks.active?.logLines.joined(separator: "\n") ?? tasks.logText()
                    app.copyToPasteboard(text)
                }
                Button(app.t("help.open_logs")) { app.openLogFolder() }
                Button(app.t("app.clear_logs", zh: "清空日志", en: "Clear log")) { tasks.clearLogs() }
            }
            .controlSize(.small)
            .padding(.horizontal, 14)
            .padding(.vertical, 6)
            LogPane(lines: expandedLines, maxHeight: 180, emptyText: app.t("state.idle"))
                .padding(.horizontal, 14)
                .padding(.bottom, 8)
        }
        .overlay(alignment: .top) { Divider() }
    }
}
