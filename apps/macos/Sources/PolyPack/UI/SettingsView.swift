import SwiftUI
import AppKit

struct SettingsView: View {
    @EnvironmentObject private var app: AppModel
    @State private var envText = ""
    @State private var envError: String?
    @State private var toolKey = ToolEnv.keys.first?.key ?? ""
    @State private var toolValue = ""
    @State private var toolError: String?

    private var baselinePath: String {
        let env = ProcessInfo.processInfo.environment["PATH"] ?? ""
        return env.isEmpty ? Sidecar.defaultPath : env
    }

    private var currentToolMeta: ToolEnvKey? { ToolEnv.meta(for: toolKey) }

    var body: some View {
        PageScaffold(title: app.t("settings.title")) {
            if let error = app.settingsError {
                ErrorCard(problem: error)
            }
            generalCard
            diagnosticsCard
            envCard
        }
        .onAppear(perform: syncFromSettings)
        .onChange(of: app.settings.envOverrides) { next in
            envText = renderEnv(next)
            if let value = next[toolKey] { toolValue = value }
        }
    }

    // MARK: - General

    private var generalCard: some View {
        Card {
            SectionHeader(title: app.t("settings.appearance"))
            FormField(app.t("settings.theme")) {
                Picker("", selection: Binding(get: { app.settings.theme }, set: { app.setTheme($0) })) {
                    Text(app.t("settings.appearance_system")).tag("system")
                    Text(app.t("settings.theme_light")).tag("light")
                    Text(app.t("settings.theme_dark")).tag("dark")
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .frame(width: 260)
            }
            FormField(app.t("settings.language")) {
                Picker("", selection: Binding(get: { app.settings.lang }, set: { app.setLanguageMode($0) })) {
                    Text(app.t("settings.follow_system", zh: "跟随系统", en: "Follow system")).tag("system")
                    Text("简体中文").tag("zh")
                    Text("English").tag("en")
                }
                .labelsHidden()
                .frame(maxWidth: 220, alignment: .leading)
            }
            Divider()
            FormField(app.t("build.mode", zh: "构建页面模式", en: "Build page mode")) {
                Picker("", selection: Binding(get: { app.settings.mode }, set: { app.setBuildMode($0) })) {
                    Text(app.t("build.simple_mode")).tag("simple")
                    Text(app.t("build.advanced_mode")).tag("advanced")
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .frame(width: 260)
            }
            FormField(app.t("settings.default_profile", zh: "默认构建配置", en: "Default build profile")) {
                Picker("", selection: Binding(get: { app.settings.defaultProfile }, set: { app.setDefaultProfile($0) })) {
                    Text(app.t("build.profile_local", zh: "本地 (local)", en: "Local (local)")).tag("local")
                    Text(app.t("build.profile_ci", zh: "CI (ci)", en: "CI (ci)")).tag("ci")
                }
                .labelsHidden()
                .frame(maxWidth: 220, alignment: .leading)
            }
            FormField(app.t("settings.startup")) {
                Picker("", selection: Binding(get: { app.settings.startup }, set: { app.setStartup($0) })) {
                    Text(app.t("settings.startup_home", zh: "显示首页", en: "Show Home")).tag("home")
                    Text(app.t("settings.startup_restore", zh: "恢复上次工程", en: "Restore last project")).tag("restore")
                }
                .labelsHidden()
                .frame(maxWidth: 220, alignment: .leading)
            }
            Toggle(
                app.t("settings.notifications"),
                isOn: Binding(get: { app.settings.notifications }, set: { app.setNotifications($0) })
            )
            Divider()
            FormField(app.t("settings.update_channel")) {
                Picker("", selection: Binding(get: { app.settings.updateChannel }, set: { app.setUpdateChannel($0) })) {
                    Text(app.t("settings.channel_stable", zh: "稳定版 (stable)", en: "Stable (stable)")).tag("stable")
                    Text(app.t("settings.channel_beta", zh: "测试版 (beta)", en: "Beta (beta)")).tag("beta")
                }
                .labelsHidden()
                .frame(maxWidth: 220, alignment: .leading)
            }
            Text(app.t(
                "settings.update_note",
                zh: "macOS 客户端当前未接入应用内自动更新；「检查更新」会打开 Releases 页面，由你手动下载安装。",
                en: "The macOS client does not ship an in-app updater yet; Check updates opens the Releases page for a manual download."
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
            Text(app.isZh ? Docs.otaDistinctionZh : Docs.otaDistinctionEn)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Button(app.t("settings.check_update")) {
                app.openURL(Docs.releasesURL)
            }
        }
    }

    // MARK: - Diagnostics & about

    private var diagnosticsCard: some View {
        Card {
            SectionHeader(title: app.t("settings.about"))
            InfoRow(label: app.t("settings.gui_version"), value: AppInfo.version)
            InfoRow(label: app.t("settings.cli_version"), value: app.cliVersion ?? app.t("state.unknown", zh: "未知", en: "Unknown"))
            InfoRow(label: app.t("settings.cli_path"), value: app.sidecarPath ?? "—", mono: true)
            if let sidecarError = app.sidecarError {
                ErrorCard(problem: sidecarError, onRetry: { _ = try? app.resolveSidecar() })
            }
            HStack(spacing: 8) {
                Button(app.t("common.copy_diagnostics")) { app.copyDiagnostics() }
                Button(app.t("settings.export_diagnostics")) {
                    if let url = FileDialogs.saveFile(
                        title: app.t("settings.export_diagnostics"),
                        defaultName: "polypack-diagnostics.txt"
                    ) {
                        app.exportDiagnostics(to: url)
                    }
                }
                Button(app.t("settings.open_config_dir")) {
                    app.reveal(path: app.settingsURL.deletingLastPathComponent())
                }
                Button(app.t("help.open_logs")) { app.openLogFolder() }
            }
            .controlSize(.small)
            Divider()
            HStack(spacing: 8) {
                Button(app.t("onboarding.reset", zh: "重新运行引导", en: "Run onboarding again")) {
                    app.updateSettings { $0.onboardingDone = false }
                }
                Button(app.t("nav.about")) { app.showAboutSheet = true }
                Spacer()
            }
            .controlSize(.small)
            Text(app.t("settings.docs_links", zh: "文档与链接", en: "Docs & links"))
                .font(.caption.weight(.medium))
                .foregroundStyle(.secondary)
            HStack(spacing: 12) {
                ForEach(Docs.links.prefix(4)) { link in
                    Button(link.label(lang: app.lang)) { app.openURL(link.url) }
                        .buttonStyle(.link)
                        .font(.caption)
                }
            }
        }
    }

    // MARK: - Environment & paths

    private var envCard: some View {
        Card {
            SectionHeader(title: app.t("settings.env_title"), subtitle: app.t("settings.secrets_in_keychain"))
            Text(app.t("settings.path_augment")).font(.callout.weight(.medium))
            Text(app.t("settings.path_augment_hint")).font(.caption).foregroundStyle(.secondary)
            if app.settings.extraPath.isEmpty {
                Text(app.t("settings.extra_path_empty", zh: "尚未补全任何目录。", en: "No directories prepended."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(app.settings.extraPath.indices, id: \.self) { index in
                        let dir = app.settings.extraPath[index]
                        HStack(spacing: 6) {
                            Text(dir).font(.system(.caption, design: .monospaced)).lineLimit(1).truncationMode(.middle)
                            Spacer()
                            Button(app.t("common.remove")) {
                                app.updateSettings { $0.extraPath.removeAll { $0 == dir } }
                            }
                            .controlSize(.small)
                        }
                    }
                }
            }
            HStack(spacing: 8) {
                Button(app.t("settings.add_path", zh: "添加目录…", en: "Add directory…")) {
                    if let url = FileDialogs.chooseFolder(title: app.t("settings.path_augment")) {
                        let path = url.path
                        app.updateSettings { settings in
                            if !settings.extraPath.contains(path) { settings.extraPath.append(path) }
                        }
                    }
                }
                Button(app.importingPath ? app.t("state.running") : app.t("settings.import_shell_path")) {
                    app.importShellPath()
                }
                .disabled(app.importingPath)
            }
            .controlSize(.small)
            VStack(alignment: .leading, spacing: 4) {
                Text(app.t("settings.effective_path", zh: "生效 PATH 来源", en: "Effective PATH sources"))
                    .font(.caption.weight(.medium))
                    .foregroundStyle(.secondary)
                CodeBlock(
                    text: ToolEnv.formatPathSources(baseline: baselinePath, extra: app.settings.extraPath, lang: app.lang),
                    copyable: false
                )
            }
            Divider()
            toolOverrideSection
            Divider()
            envOverridesSection
        }
    }

    private var toolOverrideSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(app.t("settings.tool_overrides")).font(.callout.weight(.medium))
            if let meta = currentToolMeta {
                Picker(app.t("settings.tool_key", zh: "工具变量", en: "Tool key"), selection: Binding(
                    get: { toolKey },
                    set: { next in
                        toolKey = next
                        toolValue = app.settings.envOverrides[next] ?? ""
                        toolError = nil
                    }
                )) {
                    ForEach(ToolEnv.keys, id: \.key) { item in
                        Text(app.settings.envOverrides[item.key] == nil ? item.key : "\(item.key) •").tag(item.key)
                    }
                }
                .frame(maxWidth: 380)
                Text(meta.label(lang: app.lang))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 8) {
                    TextField("", text: $toolValue)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                    if meta.kind == .dir || meta.kind == .file {
                        Button(app.t("common.choose_folder")) { chooseToolPath(meta) }
                            .controlSize(.small)
                    }
                }
                HStack(spacing: 8) {
                    Button(app.t("common.save")) { applyToolOverride() }
                        .buttonStyle(.borderedProminent)
                    Button(app.t("settings.reset_inherited", zh: "恢复默认（继承）", en: "Reset to inherited")) {
                        resetToolOverride()
                    }
                }
                .controlSize(.small)
                if app.settings.envOverrides[meta.key] != nil {
                    Text(app.t("settings.override_active", zh: "当前使用应用覆盖值。", en: "App override is active."))
                        .font(.caption)
                        .foregroundStyle(Brand.cyan)
                } else {
                    Text(app.t("settings.inherited_override"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                if let error = toolError {
                    Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private var envOverridesSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(app.t("settings.env_title")).font(.callout.weight(.medium))
            Text(app.t("settings.env_hint"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            TextEditor(text: $envText)
                .font(.system(.caption, design: .monospaced))
                .frame(minHeight: 90, maxHeight: 140)
                .padding(4)
                .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color(nsColor: .separatorColor).opacity(0.5), lineWidth: 1))
            HStack(spacing: 8) {
                Button(app.t("settings.save_env", zh: "保存环境变量", en: "Save environment")) {
                    saveEnvText()
                }
                Button(app.t("settings.reload_env", zh: "还原", en: "Revert")) {
                    envText = renderEnv(app.settings.envOverrides)
                    envError = nil
                }
                Spacer()
            }
            .controlSize(.small)
            if let error = envError {
                Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
            }
            Text(app.t("settings.secrets_in_keychain"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    // MARK: - Actions

    private func syncFromSettings() {
        envText = renderEnv(app.settings.envOverrides)
        toolValue = app.settings.envOverrides[toolKey] ?? ""
    }

    private func renderEnv(_ values: [String: String]) -> String {
        values.keys.sorted().map { "\($0)=\(values[$0] ?? "")" }.joined(separator: "\n")
    }

    private func chooseToolPath(_ meta: ToolEnvKey) {
        let start: URL? = toolValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? nil
            : URL(fileURLWithPath: (toolValue as NSString).expandingTildeInPath)
        if meta.kind == .dir {
            if let url = FileDialogs.chooseFolder(title: meta.label(lang: app.lang), start: start) {
                toolValue = url.path
            }
        } else if let url = FileDialogs.chooseFile(title: meta.label(lang: app.lang), start: start) {
            toolValue = url.path
        }
    }

    private func applyToolOverride() {
        guard let meta = currentToolMeta else { return }
        let value = toolValue.trimmingCharacters(in: .whitespacesAndNewlines)
        if let error = ToolEnv.validate(key: meta.key, value: value) {
            toolError = error.message(lang: app.lang, key: meta.key)
            return
        }
        toolError = nil
        let key = meta.key
        app.updateSettings { $0.envOverrides[key] = value }
        app.showToast(app.t("settings.saved"))
    }

    private func resetToolOverride() {
        guard let meta = currentToolMeta else { return }
        toolError = nil
        let key = meta.key
        app.updateSettings { $0.envOverrides.removeValue(forKey: key) }
        toolValue = ""
        app.showToast(app.t("settings.saved"))
    }

    private func saveEnvText() {
        var next: [String: String] = [:]
        var problems: [String] = []
        let lines = envText.split(whereSeparator: \.isNewline)
        for (index, rawLine) in lines.enumerated() {
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            if line.isEmpty || line.hasPrefix("#") { continue }
            guard let eq = line.firstIndex(of: "=") else {
                problems.append(app.t("settings.env_line_error", zh: "第 \(index + 1) 行缺少 '='", en: "Line \(index + 1) is missing '='"))
                continue
            }
            let key = String(line[..<eq]).trimmingCharacters(in: .whitespaces)
            let value = String(line[line.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
            if Settings.isSecretEnvKey(key) {
                problems.append(app.t("settings.env_secret_blocked", zh: "\(key)：机密类变量不写入设置文件，请使用签名/钥匙串。", en: "\(key): secret keys are not stored in settings.json; use Signing / Keychain."))
                continue
            }
            if !Settings.isAllowedEnvKey(key) {
                problems.append(app.t("settings.env_key_blocked", zh: "\(key)：不是允许的环境变量名。", en: "\(key): not an allowed environment key."))
                continue
            }
            if value.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) {
                problems.append(app.t("settings.env_value_blocked", zh: "\(key)：值不能包含控制字符。", en: "\(key): value must not contain control characters."))
                continue
            }
            next[key] = value
        }
        if problems.isEmpty {
            envError = nil
            app.updateSettings { $0.envOverrides = next }
            app.showToast(app.t("settings.saved"))
        } else {
            envError = problems.joined(separator: "\n")
        }
    }
}
