import SwiftUI

struct PublishView: View {
    struct TargetSpec {
        let id: String
        let profile: String
        let env: String
        let channel: String
    }

    static let targets: [TargetSpec] = [
        TargetSpec(id: "wechat", profile: "publish-wechat", env: "POLYPACK_WECHAT_CRED", channel: "wechat-open-platform"),
        TargetSpec(id: "alipay", profile: "publish-alipay", env: "POLYPACK_ALIPAY_CRED", channel: "alipay-open-platform"),
        TargetSpec(id: "douyin", profile: "publish-douyin", env: "POLYPACK_DOUYIN_CRED", channel: "douyin-open-platform"),
        TargetSpec(id: "quickapp", profile: "publish-quickapp", env: "POLYPACK_QUICKAPP_CRED", channel: "quickapp-union-store")
    ]

    @EnvironmentObject private var app: AppModel
    @State private var target = "wechat"
    @State private var channel = ""
    @State private var appid = ""
    @State private var version = ""
    @State private var description = ""
    @State private var packagePath = ""
    @State private var materialMode = 0
    @State private var metadataRoot = ""
    @State private var metadataLocale = ""
    @State private var materialsFile = ""
    @State private var apiBase = ""
    @State private var dryRun = true
    @State private var inputError: String?

    private var spec: TargetSpec {
        PublishView.targets.first { $0.id == target } ?? PublishView.targets[0]
    }

    private var configPath: String { app.project?.configPath.path ?? "" }

    private var effectiveChannel: String {
        let trimmed = channel.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? spec.channel : trimmed
    }

    private var credentialInKeychain: Bool {
        (try? app.keychain.get(account: spec.profile)) != nil
    }

    private var isQuickApp: Bool { target == "quickapp" }

    private var blocker: String? {
        if isQuickApp {
            return app.t("publish.quickapp_unavailable")
        }
        if appid.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return app.t("publish.appid_required", zh: "请填写应用 ID。", en: "App ID is required.")
        }
        if version.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return app.t("publish.version_required", zh: "请填写版本号。", en: "Version is required.")
        }
        if materialMode == 1 && metadataRoot.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return app.t("publish.metadata_required", zh: "请选择商店材料目录。", en: "Choose the store metadata directory.")
        }
        if materialMode == 2 && materialsFile.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return app.t("publish.materials_required", zh: "请选择提审材料文件。", en: "Choose the materials file.")
        }
        return nil
    }

    private var checkMetadataBlocker: String? {
        if materialMode != 1 {
            return app.t("publish.check_metadata_hint", zh: "仅在「商店材料目录」模式下可校验材料。", en: "Material validation is available in store-metadata-directory mode only.")
        }
        if metadataRoot.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return app.t("publish.metadata_required", zh: "请选择商店材料目录。", en: "Choose the store metadata directory.")
        }
        return nil
    }

    var body: some View {
        PageScaffold(title: app.t("publish.title")) {
            if app.project == nil {
                EmptyState(
                    systemImage: "paperplane",
                    title: app.t("build.no_project"),
                    message: app.t("project.no_project_hint"),
                    actionTitle: app.t("header.open_project"),
                    action: { app.openProjectPanel() }
                )
            } else {
                if isQuickApp {
                    InlineNotice(text: app.t("publish.quickapp_unavailable"), tone: .warning)
                }
                inputCard
                RunnerPanel()
                placeholderCard
            }
        }
        .onAppear {
            if version.isEmpty { version = app.project?.summary.packageVersion ?? "" }
        }
    }

    // MARK: - Form

    private var inputCard: some View {
        Card {
            SectionHeader(title: app.t("publish.title"), subtitle: app.t("publish.idempotent_note"))
            FormField(app.t("publish.target")) {
                Picker("", selection: $target) {
                    ForEach(PublishView.targets.indices, id: \.self) { index in
                        Text("\(Platform.targetLabel(PublishView.targets[index].id)) (\(PublishView.targets[index].id))")
                            .tag(PublishView.targets[index].id)
                    }
                }
                .labelsHidden()
                .frame(maxWidth: 300, alignment: .leading)
            }
            FormField(app.t("publish.channel"), hint: app.t("publish.channel_hint", zh: "留空则使用该目标的默认渠道：\(spec.channel)", en: "Leave blank to use the target's default channel: \(spec.channel)")) {
                TextField(spec.channel, text: $channel)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 360)
            }
            FormField(app.t("publish.appid")) {
                TextField("wx0000000000000000", text: $appid)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 360)
            }
            FormField(app.t("publish.version")) {
                TextField("0.1.0", text: $version)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 240)
            }
            FormField(app.t("publish.description", zh: "版本描述", en: "Release notes")) {
                TextField("", text: $description)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 420)
            }
            FormField(app.t("publish.package")) {
                HStack(spacing: 8) {
                    TextField(app.t("publish.package_default", zh: "留空按目标产物默认位置定位", en: "Blank uses the target's default artifact location"), text: $packagePath)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                        .frame(maxWidth: 420)
                    Button(app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                        if let url = FileDialogs.chooseFile(title: app.t("publish.package")) { packagePath = url.path }
                    }
                    .controlSize(.small)
                }
            }
            FormField("Credential") {
                HStack(spacing: 8) {
                    Text("\(spec.env) ← \(spec.profile)")
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(.secondary)
                    StatusBadge(
                        text: credentialInKeychain
                            ? app.t("signing.status_available")
                            : app.t("signing.status_unconfigured"),
                        systemImage: credentialInKeychain ? "checkmark.circle.fill" : "circle.dashed",
                        color: credentialInKeychain ? Brand.green : Brand.amber
                    )
                    Button(app.t("signing.manage", zh: "前往签名与凭据", en: "Open Signing & Credentials")) {
                        app.page = .signing
                    }
                    .controlSize(.small)
                }
            }
            Text(app.t("signing.value_hidden"))
                .font(.caption)
                .foregroundStyle(.secondary)
            Divider()
            FormField(app.t("publish.materials")) {
                Picker("", selection: $materialMode) {
                    Text(app.t("publish.mode_none", zh: "不附带", en: "None")).tag(0)
                    Text(app.t("publish.metadata_dir")).tag(1)
                    Text(app.t("publish.mode_file", zh: "提审材料文件", en: "Materials file")).tag(2)
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .frame(maxWidth: 420)
            }
            if materialMode == 1 {
                FormField(app.t("publish.metadata_dir")) {
                    HStack(spacing: 8) {
                        TextField("", text: $metadataRoot)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(.callout, design: .monospaced))
                            .frame(maxWidth: 420)
                        Button(app.t("common.choose_folder")) {
                            if let url = FileDialogs.chooseFolder(title: app.t("publish.metadata_dir")) { metadataRoot = url.path }
                        }
                        .controlSize(.small)
                    }
                }
                FormField(app.t("publish.metadata_locale", zh: "材料语言（locale）", en: "Metadata locale"), hint: app.t("publish.metadata_locale_hint", zh: "留空使用默认值 default；缺失时回退 default 并给出告警。", en: "Blank uses default; missing entries fall back to default with a warning.")) {
                    TextField("default", text: $metadataLocale)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                        .frame(maxWidth: 200)
                }
            } else if materialMode == 2 {
                FormField(app.t("publish.materials_file", zh: "提审材料 JSON 文件", en: "Materials JSON file")) {
                    HStack(spacing: 8) {
                        TextField("", text: $materialsFile)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(.callout, design: .monospaced))
                            .frame(maxWidth: 420)
                        Button(app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                            if let url = FileDialogs.chooseFile(title: app.t("publish.materials")) { materialsFile = url.path }
                        }
                        .controlSize(.small)
                    }
                }
            }
            FormField(app.t("publish.api_base", zh: "平台 API 端点（可选）", en: "Platform API endpoint (optional)"), hint: app.t("publish.api_base_hint", zh: "快应用联盟商店无公开端点，需显式填写；其余平台一般留空。", en: "The QuickApp Union Store has no public endpoint and needs an explicit URL; other platforms usually leave this blank.")) {
                TextField("https://", text: $apiBase)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 360)
            }
            Toggle(app.t("publish.dry_run"), isOn: $dryRun)
            Text(app.t("publish.dry_run_note"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let error = inputError {
                Text(error)
                    .font(.caption)
                    .foregroundStyle(Brand.rose)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let blocker = blocker, !dryRun || isQuickApp {
                Text(blocker)
                    .font(.caption)
                    .foregroundStyle(Brand.rose)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                Button(app.t("publish.check_metadata_button", zh: "校验材料", en: "Check metadata")) {
                    runCheckMetadata()
                }
                .disabled(checkMetadataBlocker != nil || app.runner.running || isQuickApp)
                if let hint = checkMetadataBlocker, !isQuickApp {
                    Text(hint).font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
            }
            HStack(spacing: 8) {
                Button(app.t("publish.submit")) { startPublish() }
                    .buttonStyle(.borderedProminent)
                    .disabled(blocker != nil || app.runner.running)
                if !dryRun && !credentialInKeychain && !isQuickApp {
                    Text(app.t("publish.credential_missing", zh: "钥匙串中还没有 \(spec.profile)，请先在签名与凭据页添加。", en: "Keychain has no \(spec.profile) yet; add it in Signing & Credentials first."))
                        .font(.caption)
                        .foregroundStyle(Brand.amber)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if app.tasks.isRunning && !app.runner.running {
                    Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
        }
    }

    // MARK: - Honest placeholders

    private var placeholderCard: some View {
        Card {
            SectionHeader(title: app.t("publish.receipt_timeline"))
            Text(app.t(
                "publish.receipt_placeholder",
                zh: "当前 macOS 客户端不解析发布回执与轮询时间线；提交结果、受理编号与轮询事件请查看上方运行输出或 CLI 回执文件。",
                en: "The macOS client does not parse publish receipts or polling timelines yet; check the runner output above or the CLI receipt files for submission IDs and polling events."
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
            Divider()
            SectionHeader(title: app.t("publish.metadata_warnings"))
            Text(app.t(
                "publish.metadata_warnings_placeholder",
                zh: "图形化商店材料编辑与告警面板尚未实现；请直接编辑工程内的 metadata 文件并用「校验材料」查看 CLI 输出的违规项。",
                en: "The graphical store metadata editor and warnings panel are not implemented yet; edit the metadata files in your project and use Check metadata to see CLI violations."
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    // MARK: - Actions

    private func buildInput() -> CommandArgs.PublishInput {
        let materials: CommandArgs.MaterialsMode
        switch materialMode {
        case 1:
            materials = .metadataDir(
                root: metadataRoot.trimmingCharacters(in: .whitespacesAndNewlines),
                locale: metadataLocale.trimmingCharacters(in: .whitespacesAndNewlines)
            )
        case 2:
            materials = .materialsFile(path: materialsFile.trimmingCharacters(in: .whitespacesAndNewlines))
        default:
            materials = .none
        }
        let pkg = packagePath.trimmingCharacters(in: .whitespacesAndNewlines)
        let base = apiBase.trimmingCharacters(in: .whitespacesAndNewlines)
        return CommandArgs.PublishInput(
            config: configPath,
            target: target,
            channel: channel.trimmingCharacters(in: .whitespacesAndNewlines),
            appid: appid.trimmingCharacters(in: .whitespacesAndNewlines),
            version: version.trimmingCharacters(in: .whitespacesAndNewlines),
            description: description,
            package: pkg.isEmpty ? nil : pkg,
            credentialEnv: spec.env,
            materials: materials,
            apiBase: base.isEmpty ? nil : base,
            dryRun: dryRun
        )
    }

    private func runCheckMetadata() {
        let root = metadataRoot.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !root.isEmpty else { return }
        app.runCommand(
            title: "polypack publish --check-metadata",
            args: CommandArgs.checkMetadataArgs(config: configPath, channel: effectiveChannel, metadataRoot: root),
            cwd: app.project?.root
        )
    }

    private func startPublish() {
        inputError = nil
        let input = buildInput()
        var taskEnv: [String: String] = [:]
        if !dryRun {
            do {
                taskEnv[spec.env] = try app.keychain.get(account: spec.profile)
            } catch let error as KeychainError {
                inputError = Keychain.errorText(error, lang: app.lang)
                return
            } catch {
                inputError = error.localizedDescription
                return
            }
        }
        app.runCommand(
            title: "polypack publish",
            args: CommandArgs.publishArgs(input),
            cwd: app.project?.root,
            taskEnv: taskEnv
        )
    }
}
