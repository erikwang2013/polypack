import SwiftUI

struct ToolboxView: View {
    @EnvironmentObject private var app: AppModel

    @State private var mode = 0
    @State private var scanDir = ""
    @State private var scanHistory = false
    @State private var hookDir = ""
    @State private var cleanCache = ToolboxArgs.CleanSelection.defaultSelection.cache
    @State private var cleanArtifacts = ToolboxArgs.CleanSelection.defaultSelection.artifacts
    @State private var cleanPackages = ToolboxArgs.CleanSelection.defaultSelection.packages
    @State private var cleanAll = ToolboxArgs.CleanSelection.defaultSelection.all
    @State private var confirmClean = false
    @State private var confirmHook = false
    @State private var devHost = ToolboxArgs.defaultHost
    @State private var devPort = String(ToolboxArgs.defaultPort)
    @State private var devicesText = ""
    @State private var previewTimeout = "900"
    @State private var previewAt = "0"
    @State private var errorText: String?

    var body: some View {
        PageScaffold(title: app.t("toolbox.title")) {
            Card {
                Picker("", selection: $mode) {
                    Text(app.t("toolbox.doctor")).tag(0)
                    Text(app.t("toolbox.scan")).tag(1)
                    Text(app.t("toolbox.clean")).tag(2)
                    Text(app.t("toolbox.dev_preview")).tag(3)
                    Text(app.t("toolbox.device_preview")).tag(4)
                    Text(app.t("toolbox.install_hook")).tag(5)
                    Text(app.t("toolbox.logs")).tag(6)
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .frame(maxWidth: 760)
                Divider()
                switch mode {
                case 0: doctorSection
                case 1: scanSection
                case 2: cleanSection
                case 3: devSection
                case 4: previewSection
                case 5: hookSection
                default: logsSection
                }
                if let error = errorText {
                    Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
                }
            }
            RunnerPanel()
        }
        .alert(
            app.t("toolbox.clean_confirm_title", zh: "确认清理缓存与产物？", en: "Confirm cleanup of cache and artifacts?"),
            isPresented: $confirmClean
        ) {
            Button(app.t("common.cancel"), role: .cancel) {}
            Button(app.t("toolbox.clean_execute"), role: .destructive) { runClean(yes: true) }
        } message: {
            Text(app.t("toolbox.clean_confirm_message", zh: "将永久删除所选缓存与产物快照；建议先运行预演列表确认。", en: "Selected cache entries and artifact snapshots will be permanently deleted; run the preview list first."))
        }
        .alert(
            app.t("toolbox.install_hook"), isPresented: $confirmHook
        ) {
            Button(app.t("common.cancel"), role: .cancel) {}
            Button(app.t("common.confirm", zh: "安装", en: "Install")) { runInstallHook() }
        } message: {
            Text(app.t("toolbox.install_hook_confirm", zh: "会在扫描目录的 git hooks 中安装 pre-commit 密钥扫描钩子，修改仓库元数据。", en: "Installs a pre-commit secret scan hook into the scan directory's git hooks, modifying repository metadata."))
        }
        .onAppear {
            if scanDir.isEmpty { scanDir = app.project?.root.path ?? "" }
            if hookDir.isEmpty { hookDir = app.project?.root.path ?? "" }
        }
    }

    // MARK: - Doctor

    @ViewBuilder
    private var doctorSection: some View {
        HStack(spacing: 8) {
            Button(app.t("common.recheck")) { app.runDoctor() }
                .disabled(app.doctorRunning)
            if app.doctorRunning {
                ProgressView().controlSize(.small)
                Text(app.t("common.loading")).font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
        }
        if let error = app.doctorError {
            ErrorCard(problem: error, onRetry: { app.runDoctor() })
        }
        if let doctor = app.doctor {
            HStack(spacing: 6) {
                StatusBadge(text: app.t("onboarding.env_found", zh: "已找到 \(doctor.summary.found)", en: "Found \(doctor.summary.found)"), systemImage: "checkmark.circle.fill", color: Brand.green)
                StatusBadge(text: app.t("onboarding.env_missing", zh: "缺少 \(doctor.missingCount)", en: "Missing \(doctor.missingCount)"), systemImage: "exclamationmark.triangle.fill", color: doctor.missingCount > 0 ? Brand.amber : .secondary)
                if let host = doctor.host {
                    Text("\(host.triple) · \(host.os)/\(host.arch)").font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                }
                Spacer()
            }
            VStack(alignment: .leading, spacing: 6) {
                ForEach(orderedProbes(doctor), id: \.id) { probe in
                    ProbeStatusRow(probe: probe)
                    Divider()
                }
            }
        } else if !app.doctorRunning && app.doctorError == nil {
            Text(app.t("toolbox.doctor_empty", zh: "尚未运行环境体检。", en: "No environment check has run yet."))
                .font(.callout)
                .foregroundStyle(.secondary)
        }
    }

    private func orderedProbes(_ doctor: DoctorReport) -> [ProbeItem] {
        let priority = Platform.missingPriority(probes: doctor.probes)
        var out: [ProbeItem] = []
        for id in priority {
            if let probe = doctor.probes.first(where: { $0.id == id }) { out.append(probe) }
        }
        let seen = Set(out.map { $0.id })
        out.append(contentsOf: doctor.probes.filter { !seen.contains($0.id) })
        return out
    }

    // MARK: - Scan

    @ViewBuilder
    private var scanSection: some View {
        FormField(app.t("toolbox.scan_dir", zh: "扫描目录", en: "Scan directory")) { pathRow($scanDir, title: "scan", folder: true) }
        Toggle(app.t("toolbox.scan_history", zh: "同时扫描 git 历史（--history）", en: "Also scan git history (--history)"), isOn: $scanHistory)
        Text(app.t("toolbox.scan_note", zh: "在本机扫描目录中的疑似密钥与凭据；不会上传任何内容。", en: "Scans the local directory for suspected secrets and credentials; nothing is uploaded."))
            .font(.caption)
            .foregroundStyle(.secondary)
        runRow(app.t("toolbox.scan")) {
            do {
                let args = try ToolboxArgs.scanArgs(dir: scanDir, history: scanHistory)
                errorText = nil
                app.runCommand(title: "polypack scan", args: args, cwd: app.project?.root)
            } catch { setError(error) }
        }
    }

    // MARK: - Clean

    @ViewBuilder
    private var cleanSection: some View {
        VStack(alignment: .leading, spacing: 4) {
            Toggle(app.t("toolbox.clean_cache", zh: "构建缓存（--cache）", en: "Build cache (--cache)"), isOn: $cleanCache).disabled(cleanAll)
            Toggle(app.t("toolbox.clean_artifacts", zh: "产物快照（--artifacts）", en: "Artifact snapshots (--artifacts)"), isOn: $cleanArtifacts).disabled(cleanAll)
            Toggle(app.t("toolbox.clean_packages", zh: "打包产物（与 --artifacts 共用）", en: "Packages (shares --artifacts)"), isOn: $cleanPackages).disabled(cleanAll)
            Toggle(app.t("toolbox.clean_all", zh: "全部（--all）", en: "Everything (--all)"), isOn: $cleanAll)
        }
        Text(app.t("toolbox.clean_note", zh: "清理在工程根目录执行：默认预演只列出可回收条目与空间，确认执行才会加 --yes 实际删除。", en: "Cleanup runs at the project root: preview only lists reclaimable entries and space; confirming adds --yes to delete."))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        HStack(spacing: 8) {
            Button(app.t("toolbox.clean_dry_run")) { runClean(yes: false) }
                .disabled(app.runner.running)
            Button(app.t("toolbox.clean_execute"), role: .destructive) { confirmClean = true }
                .disabled(app.runner.running)
            if app.tasks.isRunning && !app.runner.running {
                Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
    }

    // MARK: - Dev preview

    @ViewBuilder
    private var devSection: some View {
        HStack(alignment: .top, spacing: 16) {
            FormField(app.t("toolbox.dev_host", zh: "监听地址", en: "Listen address")) {
                TextField(ToolboxArgs.defaultHost, text: $devHost)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 220)
            }
            FormField(app.t("toolbox.dev_port", zh: "端口", en: "Port")) {
                TextField(String(ToolboxArgs.defaultPort), text: $devPort)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 120)
            }
        }
        Text(app.t("toolbox.dev_note", zh: "开发预览在工程根目录运行 `polypack dev`，会占用任务通道；停止前不能同时执行构建或校验。", en: "Dev preview runs `polypack dev` at the project root and occupies the task channel; builds or verification cannot run until you stop it."))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        if app.project == nil {
            InlineNotice(text: app.t("build.no_project"), tone: .warning)
        }
        HStack(spacing: 8) {
            if app.devActive {
                ProgressView().controlSize(.small)
                Button(app.t("toolbox.dev_stop", zh: "停止预览", en: "Stop preview")) { app.stopDev() }
                if let url = app.devURL {
                    Text(url).font(.system(.caption, design: .monospaced)).foregroundStyle(Brand.cyan).textSelection(.enabled)
                    Button(app.t("toolbox.dev_open", zh: "在浏览器打开", en: "Open in browser")) { app.openURL(url) }
                }
            } else {
                Button(app.t("toolbox.dev_start", zh: "启动开发预览", en: "Start dev preview")) {
                    errorText = nil
                    app.startDev(host: devHost, port: devPort)
                }
                .buttonStyle(.borderedProminent)
                .disabled(app.tasks.isRunning || app.project == nil)
            }
            if app.tasks.isRunning && !app.devActive {
                Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
    }

    // MARK: - Device preview

    @ViewBuilder
    private var previewSection: some View {
        InlineNotice(text: app.t("toolbox.device_preview_note"), tone: .info)
        FormField(
            app.t("toolbox.devices", zh: "设备列表（每行一条）", en: "Devices (one per line)"),
            hint: app.t("toolbox.devices_hint", zh: "格式：<provider>/<device-id>/<os>[/<target>]；provider 可用 firebase-test-lab、browserstack-app-automate、aws-device-farm、self-hosted。", en: "Format: <provider>/<device-id>/<os>[/<target>]; providers: firebase-test-lab, browserstack-app-automate, aws-device-farm, self-hosted.")
        ) {
            TextEditor(text: $devicesText)
                .font(.system(.caption, design: .monospaced))
                .frame(height: 90)
                .padding(4)
                .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color(nsColor: .separatorColor).opacity(0.5), lineWidth: 1))
        }
        HStack(alignment: .top, spacing: 16) {
            FormField(app.t("toolbox.preview_timeout", zh: "租约时长（秒）", en: "Lease timeout (s)")) {
                TextField("900", text: $previewTimeout)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 140)
            }
            FormField(app.t("toolbox.preview_at", zh: "计划起点（秒，0 = 现在）", en: "Plan start (s, 0 = now)")) {
                TextField("0", text: $previewAt)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 140)
            }
        }
        runRow(app.t("toolbox.preview_run", zh: "生成租约计划（dry-run）", en: "Generate lease plan (dry-run)")) {
            do {
                let devices = devicesText.split(whereSeparator: \.isNewline).map { String($0) }
                let args = try ToolboxArgs.previewArgs(devices: devices, timeout: previewTimeout, at: previewAt)
                errorText = nil
                app.runCommand(title: "polypack preview --dry-run", args: args, cwd: app.project?.root)
            } catch { setError(error) }
        }
    }

    // MARK: - Install hook

    @ViewBuilder
    private var hookSection: some View {
        FormField(app.t("toolbox.scan_dir", zh: "扫描目录", en: "Scan directory")) { pathRow($hookDir, title: "install-hook", folder: true) }
        Text(app.t("toolbox.install_hook_note", zh: "在指定 git 仓库安装 pre-commit 钩子，提交前自动运行密钥扫描；执行前会再次确认。", en: "Installs a pre-commit hook in the given git repository to run the secret scan before commits; asks for confirmation first."))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        runRow(app.t("toolbox.install_hook")) { confirmHook = true }
    }

    // MARK: - Logs

    @ViewBuilder
    private var logsSection: some View {
        HStack(spacing: 8) {
            Button(app.t("app.copy_logs", zh: "复制日志", en: "Copy log")) {
                app.copyToPasteboard(app.tasks.logLines.map { $0.text }.joined(separator: "\n"))
            }
            Button(app.t("common.copy_diagnostics")) { app.copyDiagnostics() }
            Button(app.t("help.open_logs")) { app.openLogFolder() }
            Button(app.t("toolbox.open_log_file", zh: "定位日志文件", en: "Reveal log file")) {
                app.reveal(path: app.tasks.logFileURL)
            }
            Spacer()
        }
        .controlSize(.small)
        Text(app.tasks.logFileURL.path)
            .font(.system(.caption2, design: .monospaced))
            .foregroundStyle(.secondary)
            .textSelection(.enabled)
        LogPane(
            lines: app.tasks.logLines.map { $0.text },
            maxHeight: 300,
            emptyText: app.t("toolbox.logs_empty", zh: "暂无日志。", en: "No log lines yet.")
        )
    }

    // MARK: - Helpers & actions

    private func pathRow(_ text: Binding<String>, title: String, folder: Bool) -> some View {
        HStack(spacing: 6) {
            TextField("", text: text)
                .textFieldStyle(.roundedBorder)
                .font(.system(.caption, design: .monospaced))
                .frame(maxWidth: 420)
            Button(folder ? app.t("common.choose_folder") : app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                if folder {
                    if let url = FileDialogs.chooseFolder(title: title) { text.wrappedValue = url.path }
                } else if let url = FileDialogs.chooseFile(title: title) {
                    text.wrappedValue = url.path
                }
            }
            .controlSize(.small)
        }
    }

    private func runRow(_ title: String, action: @escaping () -> Void) -> some View {
        HStack(spacing: 8) {
            Button(title) { action() }
                .buttonStyle(.borderedProminent)
                .disabled(app.runner.running || app.devActive || app.farmWorkerActive)
            if app.tasks.isRunning && !app.runner.running {
                Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
    }

    private func setError(_ error: Error) {
        if let service = error as? ServiceError {
            errorText = service.text(lang: app.lang)
        } else {
            errorText = error.localizedDescription
        }
    }

    private func runClean(yes: Bool) {
        let selection = ToolboxArgs.CleanSelection(
            cache: cleanCache,
            artifacts: cleanArtifacts,
            packages: cleanPackages,
            all: cleanAll
        )
        do {
            let args = try ToolboxArgs.cleanArgs(selection, yes: yes)
            errorText = nil
            app.runCommand(title: yes ? "polypack clean --yes" : "polypack clean", args: args, cwd: app.project?.root)
        } catch { setError(error) }
    }

    private func runInstallHook() {
        do {
            let args = try ToolboxArgs.installHookArgs(dir: hookDir)
            errorText = nil
            app.runCommand(title: "polypack scan --install-hook", args: args, cwd: app.project?.root)
        } catch { setError(error) }
    }
}
