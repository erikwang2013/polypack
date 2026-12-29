import Foundation
import SwiftUI

struct NewProjectSheet: View {
    @EnvironmentObject private var app: AppModel
    @State private var template: CommandArgs.Template = .app
    @State private var name: String = CommandArgs.Template.app.defaultName
    @State private var version: String = CommandArgs.Template.app.defaultVersion
    @State private var folder = ""
    @State private var force = false
    @State private var showPreview = false
    @State private var done: CommandArgs.InitReport?
    @State private var startError: Problem?

    private var resolvedDir: String {
        var raw = folder.trimmingCharacters(in: .whitespacesAndNewlines)
        if raw.isEmpty { return "" }
        if raw.hasPrefix("~") { raw = (raw as NSString).expandingTildeInPath }
        if !raw.hasPrefix("/") { raw = (NSHomeDirectory() as NSString).appendingPathComponent(raw) }
        return (raw as NSString).standardizingPath
    }

    private var nameProblem: ServiceError? { CommandArgs.nameError(name) }
    private var versionProblem: ServiceError? { CommandArgs.versionError(version) }
    private var dirProblem: ServiceError? { CommandArgs.targetDirError(resolvedDir) }
    private var conflicts: [String] {
        resolvedDir.isEmpty ? [] : CommandArgs.conflicts(dir: resolvedDir, template: template)
    }

    private var canCreate: Bool {
        !app.runner.running && nameProblem == nil && versionProblem == nil && dirProblem == nil
            && !resolvedDir.isEmpty && (conflicts.isEmpty || force)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if let report = done {
                        doneContent(report)
                    } else {
                        formContent
                    }
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Divider()
            footer
        }
        .frame(width: 640, height: 580)
        .onAppear(perform: applyInitialTemplate)
    }

    private var header: some View {
        HStack(spacing: 10) {
            Image(systemName: "plus.square.on.square").foregroundStyle(Brand.cyan)
            Text(app.t("new_project.title", zh: "新建项目", en: "New project")).font(.headline)
            Spacer()
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
    }

    // MARK: - Form

    private var formContent: some View {
        VStack(alignment: .leading, spacing: 14) {
            FormField(app.t("new_project.template", zh: "模板", en: "Template")) {
                Picker("", selection: $template) {
                    ForEach(CommandArgs.Template.allCases, id: \.rawValue) { item in
                        Text(templateTitle(item)).tag(item)
                    }
                }
                .labelsHidden()
                .frame(maxWidth: 420, alignment: .leading)
            }
            FormField(app.t("new_project.name")) {
                TextField("polypack-app", text: $name)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 420)
                errorText(nameProblem)
            }
            FormField(app.t("new_project.version")) {
                TextField("0.1.0", text: $version)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 220)
                errorText(versionProblem)
            }
            FormField(
                app.t("new_project.location", zh: "保存位置", en: "Save location"),
                hint: app.t("new_project.dir_override", zh: "目标路径（可直接编辑，等同于保存位置）", en: "Target path (editable; same as save location)")
            ) {
                HStack(spacing: 8) {
                    TextField(app.t("new_project.no_folder"), text: $folder)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                    Button(app.t("common.choose_folder")) {
                        let start = resolvedDir.isEmpty ? nil : URL(fileURLWithPath: resolvedDir, isDirectory: true)
                        if let url = FileDialogs.chooseFolder(title: app.t("new_project.location", zh: "保存位置", en: "Save location"), start: start) {
                            folder = url.path
                        }
                    }
                }
                errorText(dirProblem)
            }
            if !resolvedDir.isEmpty && !conflicts.isEmpty {
                InlineNotice(
                    text: "\(app.t("new_project.conflicts_title", zh: "目标目录已存在以下模板文件：", en: "These template files already exist in the target folder:")) \(conflicts.joined(separator: ", "))",
                    tone: .warning
                )
                Toggle(app.t("new_project.force", zh: "覆盖已有文件", en: "Overwrite existing files"), isOn: $force)
                if !force {
                    Text(app.t("new_project.conflicts_block", zh: "存在冲突：勾选「覆盖已有文件」或更换保存位置。", en: "Conflicts found: tick Overwrite existing files or change the location."))
                        .font(.caption)
                        .foregroundStyle(Brand.amber)
                }
            }
            DisclosureGroup(isExpanded: $showPreview) {
                VStack(alignment: .leading, spacing: 6) {
                    Text(app.t("new_project.preview_title", zh: "polypack.toml 摘要（以 CLI 实际生成为准）", en: "polypack.toml summary (CLI output is authoritative)"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    CodeBlock(text: previewToml, copyable: false)
                }
                .padding(.top, 6)
            } label: {
                Text(app.t("new_project.advanced", zh: "高级", en: "Advanced")).font(.caption.weight(.medium))
            }
            if let error = startError {
                ErrorCard(problem: error)
            }
            if app.runner.running || app.runner.status != nil || app.runner.error != nil {
                RunnerPanel()
            }
        }
        .onChange(of: template) { next in
            if name.isEmpty || name == CommandArgs.Template.app.defaultName || name == CommandArgs.Template.watchos.defaultName {
                name = next.defaultName
            }
            if version.isEmpty { version = next.defaultVersion }
            force = false
        }
    }

    private var previewToml: String {
        if template == .watchos {
            return """
            schema = 1

            [package]
            name = "\(name)"
            version = "\(version)"

            [ui]
            framework = "swiftui"
            entry = "WatchApp/ContentView.swift"

            [targets.watchos]
            format = "watch"
            """
        }
        return """
        schema = 1

        [package]
        name = "\(name)"
        version = "\(version)"

        [ui]
        framework = "react"
        entry = "ui/index.html"

        [core]
        crate = "core"

        [targets.macos]
        format = "dmg"
        """
    }

    // MARK: - Done

    private func doneContent(_ report: CommandArgs.InitReport) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Image(systemName: "checkmark.seal.fill").foregroundStyle(Brand.green)
                Text(app.t("new_project.done_title", zh: "项目已创建", en: "Project created")).font(.headline)
            }
            Card {
                InfoRow(label: app.t("project.package_name"), value: report.packageName)
                InfoRow(label: app.t("project.package_version"), value: report.packageVersion)
                InfoRow(label: app.t("new_project.location", zh: "保存位置", en: "Save location"), value: report.root, mono: true)
            }
            Text(app.t("new_project.files_title", zh: "已创建文件", en: "Created files")).font(.caption.weight(.medium)).foregroundStyle(.secondary)
            CodeBlock(text: report.files.joined(separator: "\n"), copyable: false)
        }
    }

    // MARK: - Footer

    @ViewBuilder
    private var footer: some View {
        HStack(spacing: 10) {
            Spacer()
            if let report = done {
                Button(app.t("new_project.enter", zh: "进入项目", en: "Open project")) {
                    enterProject(report)
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
            } else {
                Button(app.t("common.cancel")) { close() }
                    .keyboardShortcut(.cancelAction)
                Button(app.runner.running ? app.t("state.running") : app.t("new_project.create")) {
                    create()
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
                .disabled(!canCreate)
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
    }

    // MARK: - Actions

    private func applyInitialTemplate() {
        if let initial = app.newProjectTemplate {
            template = initial
            name = initial.defaultName
            version = initial.defaultVersion
            app.newProjectTemplate = nil
        }
    }

    private func templateTitle(_ item: CommandArgs.Template) -> String {
        switch item {
        case .app:
            return app.t(
                "new_project.template_app",
                zh: "全栈示例应用（app）",
                en: "Full-stack sample app (app)"
            )
        case .watchos:
            return app.t(
                "new_project.template_watchos",
                zh: "watchOS 伴生模板（实验）（watchos）",
                en: "watchOS companion template (experimental) (watchos)"
            )
        }
    }

    @ViewBuilder
    private func errorText(_ error: ServiceError?) -> some View {
        if let error = error {
            Text(error.text(lang: app.lang))
                .font(.caption)
                .foregroundStyle(Brand.rose)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func create() {
        guard canCreate else { return }
        startError = nil
        done = nil
        let dir = resolvedDir
        let args = CommandArgs.initArgs(template: template, name: name, version: version, dir: dir, force: force)
        let started = app.runCommand(title: "polypack init", args: args, onFinish: { outcome in
            if outcome.success && !outcome.cancelled,
               let report = CommandArgs.InitReport.fromEvents(app.runner.events) {
                done = report
            }
        })
        if !started {
            startError = app.sidecarError ?? Problem(service: ServiceError(
                zh: "无法启动 CLI 进程。",
                en: "Could not start the CLI process."
            ))
        }
    }

    private func enterProject(_ report: CommandArgs.InitReport) {
        let url = URL(fileURLWithPath: report.root, isDirectory: true)
        app.showNewProjectSheet = false
        done = nil
        app.dismissRunner()
        app.openProjectFolder(url)
        app.page = .project
    }

    private func close() {
        if app.runner.running { app.cancelRunner() }
        app.dismissRunner()
        app.showNewProjectSheet = false
    }
}
