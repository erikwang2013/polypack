import SwiftUI

struct PluginsView: View {
    @EnvironmentObject private var app: AppModel
    @State private var action = 0
    @State private var newId = ""
    @State private var newDir = ""
    @State private var newForce = false
    @State private var projectDir = ""
    @State private var wasmPath = ""
    @State private var query = ""
    @State private var spec = ""
    @State private var publisherKey = "keyring:\(PluginArgs.defaultPublisherProfile)"
    @State private var index = ""
    @State private var indexSignature = ""
    @State private var revocations = ""
    @State private var revocationsSignature = ""
    @State private var trustRoot = "keyring:\(PluginArgs.defaultIndexProfile)"
    @State private var revocationsTrustRoot = "keyring:\(PluginArgs.defaultRevocationsProfile)"
    @State private var stateDir = ""
    @State private var errorText: String?

    var body: some View {
        PageScaffold(title: app.t("plugins.title")) {
            installedCard
            actionCard
            RunnerPanel()
            placeholderCard
        }
    }

    // MARK: - Installed

    private var installedCard: some View {
        Card {
            SectionHeader(title: app.t("plugins.installed"), subtitle: app.project?.configPath.path)
            let ids = app.project?.pluginIds ?? []
            if ids.isEmpty {
                Text(app.t("plugins.none_installed", zh: "当前工程没有声明 [[plugins]] 插件。", en: "This project declares no [[plugins]] entries."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(ids, id: \.self) { id in
                        HStack(spacing: 6) {
                            Image(systemName: "puzzlepiece.extension.fill").foregroundStyle(Brand.rust).imageScale(.small)
                            Text(id).font(.system(.callout, design: .monospaced)).textSelection(.enabled)
                        }
                    }
                }
            }
            InlineNotice(text: app.t("plugins.grant_note"), tone: .info)
            Divider()
            SectionHeader(title: app.t("plugins.grant_edit_title", zh: "权限授予编辑", en: "Grant editing"))
            Text(app.t(
                "plugins.grant_placeholder",
                zh: "客户端尚未实现 grant_read / grant_write / grant_net 的图形化编辑与写回配置；请在 polypack.toml 中手动维护，CLI 仍按最小权限校验。",
                en: "Editing grant_read / grant_write / grant_net in the GUI (and writing them back to config) is not implemented yet; maintain them in polypack.toml manually — the CLI still enforces least privilege."
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    // MARK: - Actions

    private var actionCard: some View {
        Card {
            SectionHeader(title: app.t("plugins.actions", zh: "插件工具", en: "Plugin tools"))
            Picker("", selection: $action) {
                Text(app.t("plugins.new")).tag(0)
                Text(app.t("plugins.check")).tag(1)
                Text(app.t("plugins.digest", zh: "计算 WASM 摘要", en: "Digest WASM")).tag(2)
                Text(app.t("plugins.search")).tag(3)
                Text(app.t("plugins.add_from_index")).tag(4)
            }
            .labelsHidden()
            .pickerStyle(.segmented)
            .frame(maxWidth: 620)
            Divider()
            switch action {
            case 0: newForm
            case 1: checkForm
            case 2: digestForm
            case 3: searchForm
            default: addForm
            }
            if let error = errorText {
                Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
            }
            Text(app.t("plugins.verify_note", zh: "CLI 以 `polypack <子命令> --json` 运行；索引与制品只接受本地路径，不接受 URL。", en: "The CLI runs as `polypack <subcommand> --json`; indexes and artifacts accept local paths only, never URLs."))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private var newForm: some View {
        FormField(app.t("plugins.id", zh: "插件 id（kebab-case）", en: "Plugin id (kebab-case)")) {
            monoField($newId, placeholder: "my-plugin")
        }
        FormField(app.t("plugins.output_dir", zh: "生成目录（可选）", en: "Output directory (optional)")) {
            pathRow($newDir, title: "plugin new", folder: true)
        }
        Toggle(app.t("plugins.force", zh: "覆盖已存在文件（--force）", en: "Overwrite existing files (--force)"), isOn: $newForce)
        runButton(app.t("plugins.new")) { runNew() }
    }

    @ViewBuilder
    private var checkForm: some View {
        FormField(app.t("plugins.project_dir", zh: "插件工程目录", en: "Plugin project directory")) {
            pathRow($projectDir, title: "plugin check", folder: true)
        }
        runButton(app.t("plugins.check")) { runCheck() }
    }

    @ViewBuilder
    private var digestForm: some View {
        FormField(app.t("plugins.wasm_file", zh: "WASM 文件", en: "WASM file")) {
            pathRow($wasmPath, title: "plugin digest", folder: false)
        }
        runButton(app.t("plugins.digest", zh: "计算 WASM 摘要", en: "Digest WASM")) { runDigest() }
    }

    @ViewBuilder
    private var searchForm: some View {
        FormField(app.t("plugins.query", zh: "搜索词（可留空）", en: "Query (optional)")) {
            monoField($query, placeholder: "qr")
        }
        indexFields
        runButton(app.t("plugins.search")) { runSearch() }
    }

    @ViewBuilder
    private var addForm: some View {
        FormField(app.t("plugins.spec", zh: "插件 id 或 id@version", en: "Plugin id or id@version")) {
            monoField($spec, placeholder: "dev.polypack.example@1.0.0")
        }
        FormField(app.t("plugins.publisher_key", zh: "发布者公钥引用", en: "Publisher key reference")) {
            monoField($publisherKey, placeholder: "keyring:\(PluginArgs.defaultPublisherProfile)")
        }
        indexFields
        runButton(app.t("plugins.add_from_index")) { runAdd() }
    }

    @ViewBuilder
    private var indexFields: some View {
        FormField(app.t("plugins.index", zh: "签名索引路径", en: "Signed index path")) {
            pathRow($index, title: "index", folder: false)
        }
        FormField(app.t("plugins.index_signature", zh: "索引签名路径（可选）", en: "Index signature path (optional)")) {
            pathRow($indexSignature, title: "index-signature", folder: false)
        }
        FormField(app.t("plugins.revocations", zh: "吊销快照路径（可选）", en: "Revocations snapshot path (optional)")) {
            pathRow($revocations, title: "revocations", folder: false)
        }
        FormField(app.t("plugins.revocations_signature", zh: "吊销快照签名路径（可选）", en: "Revocations signature path (optional)")) {
            pathRow($revocationsSignature, title: "revocations-signature", folder: false)
        }
        HStack(alignment: .top, spacing: 16) {
            FormField(app.t("plugins.trust_root", zh: "索引信任根引用", en: "Index trust root reference")) {
                monoField($trustRoot, placeholder: "keyring:\(PluginArgs.defaultIndexProfile)")
            }
            FormField(app.t("plugins.revocations_trust_root", zh: "吊销信任根引用", en: "Revocations trust root reference")) {
                monoField($revocationsTrustRoot, placeholder: "keyring:\(PluginArgs.defaultRevocationsProfile)")
            }
        }
        FormField(app.t("plugins.state_dir", zh: "状态目录（可选）", en: "State directory (optional)")) {
            pathRow($stateDir, title: "state", folder: true)
        }
    }

    @ViewBuilder
    private var placeholderCard: some View {
        Card {
            SectionHeader(title: app.t("plugins.manage_title", zh: "启用 / 停用与移除", en: "Enable / disable & remove"))
            Text(app.t(
                "plugins.manage_placeholder",
                zh: "客户端尚未实现把插件启用到工程或从工程移除（写回 [[plugins]] 配置）的图形化操作；当前请编辑 polypack.toml，或使用上方 CLI 输出确认。",
                en: "Enabling a plugin in the project or removing it (writing back [[plugins]] config) is not implemented in the GUI yet; edit polypack.toml directly for now."
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    // MARK: - Helpers

    private func monoField(_ text: Binding<String>, placeholder: String = "") -> some View {
        TextField(placeholder, text: text)
            .textFieldStyle(.roundedBorder)
            .font(.system(.callout, design: .monospaced))
            .frame(maxWidth: 420)
    }

    @ViewBuilder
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

    private func runButton(_ title: String, action: @escaping () -> Void) -> some View {
        HStack(spacing: 8) {
            Button(title) { action() }
                .buttonStyle(.borderedProminent)
                .disabled(app.runner.running)
            if app.tasks.isRunning && !app.runner.running {
                Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
    }

    private func currentIndex() -> PluginArgs.IndexInput {
        var input = PluginArgs.IndexInput()
        input.index = index
        input.indexSignature = indexSignature
        input.revocations = revocations
        input.revocationsSignature = revocationsSignature
        input.trustRoot = trustRoot
        input.revocationsTrustRoot = revocationsTrustRoot
        input.state = stateDir
        return input
    }

    private func run(_ title: String, _ build: () throws -> [String]) {
        do {
            let args = try build()
            errorText = nil
            app.runCommand(title: title, args: args, cwd: app.project?.root)
        } catch let error as ServiceError {
            errorText = error.text(lang: app.lang)
        } catch {
            errorText = error.localizedDescription
        }
    }

    private func runNew() {
        run("polypack plugin new") { try PluginArgs.newArgs(id: newId, dir: newDir, force: newForce) }
    }

    private func runCheck() {
        run("polypack plugin check") { try PluginArgs.checkArgs(dir: projectDir) }
    }

    private func runDigest() {
        run("polypack plugin digest") { try PluginArgs.digestArgs(wasm: wasmPath) }
    }

    private func runSearch() {
        run("polypack plugin search") { try PluginArgs.searchArgs(query: query, index: currentIndex()) }
    }

    private func runAdd() {
        run("polypack plugin add") {
            try PluginArgs.addArgs(spec: spec, index: currentIndex(), publisherKey: publisherKey)
        }
    }
}
