import SwiftUI

struct ReleaseView: View {
    @EnvironmentObject private var app: AppModel
    @State private var repoDir = ""
    @State private var selectedTargets: Set<String> = []
    @State private var targetCreds: [String: String] = [:]
    @State private var globalCredential = ""
    @State private var dryRun = true
    @State private var changedOnly = false
    @State private var releaseError: String?

    @State private var channel = ""
    @State private var version = ""
    @State private var notes = ""
    @State private var baseUrl = ""
    @State private var platform = ""
    @State private var arch = ""
    @State private var packageDir = ""
    @State private var artifact = ""
    @State private var artifactSignature = ""
    @State private var output = ""
    @State private var credential = ""
    @State private var pubDate = ""
    @State private var checkManifest = ""
    @State private var checkSignature = ""
    @State private var checkTrustRoot = ""
    @State private var otaError: String?

    private var configPath: String { app.project?.configPath.path ?? "" }
    private var declaredTargets: [String] { app.project?.summary.declaredTargets ?? [] }

    var body: some View {
        PageScaffold(title: app.t("release.title")) {
            if app.project == nil {
                EmptyState(
                    systemImage: "shippingbox.and.arrow.backward",
                    title: app.t("build.no_project"),
                    message: app.t("project.no_project_hint"),
                    actionTitle: app.t("header.open_project"),
                    action: { app.openProjectPanel() }
                )
            } else {
                releaseCard
                otaCard
                otaCheckCard
                RunnerPanel()
                placeholderCard
            }
        }
        .onAppear {
            if version.isEmpty { version = app.project?.summary.packageVersion ?? "" }
        }
    }

    // MARK: - Release

    private var releaseCard: some View {
        Card {
            SectionHeader(title: app.t("release.title"))
            FormField(app.t("release.repo_dir")) {
                HStack(spacing: 8) {
                    TextField(app.t("release.repo_placeholder", zh: "本地仓库目录（可选）", en: "Local repository directory (optional)"), text: $repoDir)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                        .frame(maxWidth: 420)
                    Button(app.t("common.choose_folder")) {
                        if let url = FileDialogs.chooseFolder(title: app.t("release.repo_dir")) { repoDir = url.path }
                    }
                    .controlSize(.small)
                }
            }
            FormField(app.t("release.targets")) {
                if declaredTargets.isEmpty {
                    Text(app.t("release.no_declared_targets", zh: "工程配置未声明目标；留空表示交给 CLI 决定发布目标。", en: "The project declares no targets; leaving this empty lets the CLI decide."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                } else {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(declaredTargets, id: \.self) { target in
                            Toggle(isOn: Binding(
                                get: { selectedTargets.contains(target) },
                                set: { on in
                                    if on { selectedTargets.insert(target) } else { selectedTargets.remove(target) }
                                }
                            )) {
                                Text("\(Platform.targetLabel(target)) (\(target))").font(.callout)
                            }
                        }
                        if !selectedTargets.isEmpty {
                            Text(app.t("release.per_target_credentials", zh: "按目标凭据引用（可选，格式 target 对应 引用：keyring:name / env:VAR / vault:name）", en: "Per-target credential references (optional; reference forms: keyring:name / env:VAR / vault:name)"))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            ForEach(selectedTargets.sorted(), id: \.self) { target in
                                FormField(target) {
                                    TextField("keyring:\(target)-repo", text: Binding(
                                        get: { targetCreds[target] ?? "" },
                                        set: { targetCreds[target] = $0 }
                                    ))
                                    .textFieldStyle(.roundedBorder)
                                    .font(.system(.callout, design: .monospaced))
                                    .frame(maxWidth: 360)
                                }
                            }
                        }
                    }
                }
            }
            FormField(app.t("signing.credential_ref"), hint: app.t("release.credential_hint", zh: "全局默认凭据引用（可选），例如 env:POLYPACK_RELEASE_CRED 或 keyring:release-gpg。", en: "Global default credential reference (optional), e.g. env:POLYPACK_RELEASE_CRED or keyring:release-gpg.")) {
                TextField("keyring:<profile>", text: $globalCredential)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 360)
            }
            Toggle(app.t("release.changed_only"), isOn: $changedOnly)
            Toggle(app.t("release.dry_run"), isOn: $dryRun)
            if let error = releaseError {
                Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                Button(app.t("release.run", zh: "执行发布", en: "Run release")) { startRelease() }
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
    }

    // MARK: - OTA manifest

    private var otaCard: some View {
        Card {
            SectionHeader(title: app.t("release.ota_manifest"), subtitle: app.t("release.ota_note"))
            Text(app.isZh ? Docs.otaDistinctionZh : Docs.otaDistinctionEn)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            HStack(alignment: .top, spacing: 16) {
                VStack(alignment: .leading, spacing: 8) {
                    FormField("channel") { monoField($channel, placeholder: "stable") }
                    FormField("version") { monoField($version, placeholder: "0.1.0") }
                    FormField("platform") { monoField($platform, placeholder: "macos") }
                    FormField("arch") { monoField($arch, placeholder: "aarch64") }
                    FormField("base-url") { monoField($baseUrl, placeholder: "https://updates.example/app") }
                }
                VStack(alignment: .leading, spacing: 8) {
                    FormField("notes") { monoField($notes) }
                    FormField("pub-date") { monoField($pubDate, placeholder: "2026-01-01T00:00:00Z") }
                    FormField("credential") { monoField($credential, placeholder: "keyring:<profile>") }
                    FormField("artifact") { pathRow($artifact, title: "artifact", folder: false) }
                    FormField("artifact-signature") { pathRow($artifactSignature, title: "artifact-signature", folder: false) }
                }
            }
            HStack(spacing: 16) {
                FormField("package-dir") { pathRow($packageDir, title: "package-dir", folder: true) }
                FormField("output") { pathRow($output, title: "output", folder: false) }
            }
            if let error = otaError {
                Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                Button(app.t("release.ota_generate", zh: "生成 OTA 清单", en: "Generate OTA manifest")) { generateManifest() }
                    .disabled(app.runner.running)
                Spacer()
            }
        }
    }

    private var otaCheckCard: some View {
        Card {
            SectionHeader(title: app.t("release.ota_check"))
            HStack(alignment: .top, spacing: 16) {
                FormField("manifest") { pathRow($checkManifest, title: "manifest", folder: false) }
                FormField("signature") { pathRow($checkSignature, title: "signature", folder: false) }
                FormField("trust-root") { monoField($checkTrustRoot, placeholder: "keyring:<profile> / env:VAR") }
            }
            Button(app.t("release.ota_check")) { checkOta() }
                .disabled(app.runner.running)
        }
    }

    private var placeholderCard: some View {
        Card {
            SectionHeader(title: app.t("release.ota_versions"))
            Text(app.t(
                "release.placeholder",
                zh: "当前 macOS 客户端不管理版本副本、已发布列表与回滚，也不提供 --since 增量发布；请使用上方命令行参数或 CLI 直接操作。",
                en: "The macOS client does not manage version copies, published listings, rollback, or --since incremental releases yet; use the runner above or the CLI directly."
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    // MARK: - Field helpers

    private func monoField(_ text: Binding<String>, placeholder: String = "") -> some View {
        TextField(placeholder, text: text)
            .textFieldStyle(.roundedBorder)
            .font(.system(.callout, design: .monospaced))
            .frame(maxWidth: 320)
    }

    @ViewBuilder
    private func pathRow(_ text: Binding<String>, title: String, folder: Bool) -> some View {
        HStack(spacing: 6) {
            TextField("", text: text)
                .textFieldStyle(.roundedBorder)
                .font(.system(.caption, design: .monospaced))
                .frame(maxWidth: 300)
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

    // MARK: - Actions

    private func startRelease() {
        do {
            let repo = try LocalPath.optional(repoDir, zh: "仓库目录", en: "Repository directory") ?? ""
            var creds: [(String, String)] = []
            for target in selectedTargets.sorted() {
                let ref = (targetCreds[target] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                if !ref.isEmpty { creds.append((target, ref)) }
            }
            let input = CommandArgs.ReleaseInput(
                config: configPath,
                targets: selectedTargets.sorted(),
                repo: repo,
                globalCredential: globalCredential.trimmingCharacters(in: .whitespacesAndNewlines),
                targetCredentials: creds,
                dryRun: dryRun,
                changed: changedOnly
            )
            releaseError = nil
            app.runCommand(title: "polypack release", args: CommandArgs.releaseArgs(input), cwd: app.project?.root)
        } catch let error as ServiceError {
            releaseError = error.text(lang: app.lang)
        } catch {
            releaseError = error.localizedDescription
        }
    }

    private func generateManifest() {
        let input = CommandArgs.UpdateManifestInput(
            channel: channel,
            version: version,
            notes: notes,
            baseUrl: baseUrl,
            platform: platform,
            arch: arch,
            packageDir: packageDir,
            artifact: artifact,
            artifactSignature: artifactSignature,
            output: output,
            credential: credential,
            pubDate: pubDate
        )
        if input.channel.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || input.version.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || input.baseUrl.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || input.platform.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || input.arch.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || input.packageDir.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            otaError = app.t("release.ota_required", zh: "channel、version、base-url、platform、arch、package-dir 均为必填。", en: "channel, version, base-url, platform, arch, and package-dir are required.")
            return
        }
        otaError = nil
        app.runCommand(
            title: "polypack update manifest",
            args: CommandArgs.updateManifestArgs(input),
            cwd: app.project?.root
        )
    }

    private func checkOta() {
        let input = CommandArgs.UpdateCheckInput(
            manifest: checkManifest.trimmingCharacters(in: .whitespacesAndNewlines),
            signature: checkSignature.trimmingCharacters(in: .whitespacesAndNewlines),
            trustRoot: checkTrustRoot.trimmingCharacters(in: .whitespacesAndNewlines)
        )
        guard !input.manifest.isEmpty else {
            otaError = app.t("release.ota_manifest_required", zh: "请选择要校验的 OTA 清单文件。", en: "Choose the OTA manifest file to validate.")
            return
        }
        otaError = nil
        app.runCommand(
            title: "polypack update check",
            args: CommandArgs.updateCheckArgs(input),
            cwd: app.project?.root
        )
    }
}
