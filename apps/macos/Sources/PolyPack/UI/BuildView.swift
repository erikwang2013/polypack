import SwiftUI

struct BuildView: View {
    @EnvironmentObject private var app: AppModel
    @State private var resignTarget = "android"
    @State private var resignInput = ""
    @State private var resignOut = ""
    @State private var resignCredential = ""

    var body: some View {
        PageScaffold(title: app.t("build.title")) {
            if app.project == nil {
                EmptyState(
                    systemImage: "hammer",
                    title: app.t("build.no_project"),
                    message: app.t("project.no_project_hint"),
                    actionTitle: app.t("header.open_project"),
                    action: { app.openProjectPanel() },
                    secondaryTitle: app.t("home.new_project"),
                    secondaryAction: {
                        app.newProjectTemplate = .app
                        app.showNewProjectSheet = true
                    }
                )
            } else {
                controlsCard
                if app.settings.mode == "advanced" {
                    advancedCard
                }
                if !app.build.targets.isEmpty || !app.build.logs.isEmpty {
                    progressCard
                }
                if let error = app.buildError {
                    ErrorCard(
                        problem: error,
                        onRetry: { app.startBuild() },
                        onOpenConfig: { app.openProjectConfigInEditor() }
                    )
                }
                if !app.build.warnings.isEmpty {
                    warningsCard
                }
                if !app.build.artifacts.isEmpty {
                    artifactsCard
                }
                if !app.build.published.isEmpty {
                    publishedCard
                }
                if !app.build.logs.isEmpty {
                    logCard
                }
                if app.runner.running || app.runner.status != nil || app.runner.error != nil {
                    RunnerPanel()
                }
            }
        }
    }

    // MARK: - Controls

    private var controlsCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("build.choose_targets"))
                Spacer()
                Picker("", selection: Binding(get: { app.settings.mode }, set: { app.setBuildMode($0) })) {
                    Text(app.t("build.simple_mode")).tag("simple")
                    Text(app.t("build.advanced_mode")).tag("advanced")
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(width: 210)
            }
            if app.project?.summary.isWorkspace == true {
                workspacePicker
            } else {
                targetChoicesBlock
            }
            if let command = app.equivalentBuildCommand() {
                VStack(alignment: .leading, spacing: 4) {
                    Text(app.t("build.equivalent_command")).font(.caption.weight(.medium)).foregroundStyle(.secondary)
                    CodeBlock(text: command)
                }
            }
            HStack(spacing: 8) {
                if app.buildRunning {
                    ProgressView().controlSize(.small)
                    Text(app.t("build.running")).font(.callout).foregroundStyle(Brand.cyan)
                    Button(app.t("common.cancel")) { app.cancelBuild() }
                } else {
                    Button(app.buildButtonTitle) { app.startBuild() }
                        .buttonStyle(.borderedProminent)
                        .disabled(!app.canStartBuild)
                }
                if let blocker = app.buildStartBlocker() {
                    Text(blocker).font(.caption).foregroundStyle(Brand.amber)
                } else if app.tasks.isRunning && !app.buildRunning {
                    Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
            if let notice = app.projectNotice {
                InlineNotice(text: notice, tone: .warning)
            }
        }
    }

    private var workspacePicker: some View {
        VStack(alignment: .leading, spacing: 10) {
            Picker(
                app.t("build.member_label", zh: "成员", en: "Member"),
                selection: Binding(
                    get: { app.buildWorkspaceMember ?? "" },
                    set: { app.setWorkspaceMember($0.isEmpty ? nil : $0) }
                )
            ) {
                Text(app.t("build.workspace_all", zh: "全部成员", en: "All members")).tag("")
                ForEach(app.workspaceChoices()) { member in
                    Text(member.raw).tag(member.id)
                }
            }
            .frame(maxWidth: 360)
            if app.buildWorkspaceMember != nil {
                if app.buildMemberConfigMissing() {
                    InlineNotice(
                        text: app.t("build.member_config_missing", zh: "无法读取成员配置 polypack.toml。", en: "Cannot read the member's polypack.toml."),
                        tone: .danger
                    )
                } else {
                    targetChoicesBlock
                }
            } else if app.workspaceChoices().isEmpty {
                InlineNotice(
                    text: app.t("onboarding.no_members", zh: "工作区没有可用成员。", en: "The workspace has no usable members."),
                    tone: .warning
                )
            } else {
                InlineNotice(text: app.t("build.workspace_hint"), tone: .info)
            }
        }
    }

    @ViewBuilder
    private var targetChoicesBlock: some View {
        let choices = app.buildChoices()
        if app.catalogLoading && choices.isEmpty {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(app.t("common.loading")).font(.callout).foregroundStyle(.secondary)
            }
        } else if choices.isEmpty {
            InlineNotice(text: app.t("build.no_targets_available"), tone: .warning)
        } else {
            let recommended = choices.filter { $0.recommended && $0.available }
            let more = choices.filter { !($0.recommended && $0.available) }
            if recommended.isEmpty {
                Text(app.t("build.no_recommended", zh: "没有推荐目标；请在高级模式查看更多目标。", en: "No recommended targets; switch to Advanced to see more targets."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    Text(app.t("build.recommended")).font(.caption.weight(.medium)).foregroundStyle(.secondary)
                    ForEach(recommended, id: \.id) { choice in
                        choiceRow(choice)
                    }
                }
            }
            if app.settings.mode == "advanced" && !more.isEmpty {
                Divider()
                VStack(alignment: .leading, spacing: 4) {
                    Text(app.t("build.more_targets")).font(.caption.weight(.medium)).foregroundStyle(.secondary)
                    ForEach(more, id: \.id) { choice in
                        choiceRow(choice)
                    }
                }
            } else if app.settings.mode != "advanced" && !more.isEmpty {
                Text(app.t("build.more_targets_hint", zh: "高级模式下可查看不可达或第三方目标。", en: "Switch to Advanced to see unreachable or third-party targets."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Toggle(
                app.t("build.select_all_reachable"),
                isOn: Binding(get: { app.buildAllReachable }, set: { app.setBuildAllReachable($0) })
            )
            if !app.build.targetsExcluded.isEmpty {
                HStack(spacing: 6) {
                    Text(app.t("build.excluded_targets")).font(.caption).foregroundStyle(.secondary)
                    ForEach(app.build.targetsExcluded, id: \.self) { id in
                        StatusBadge(text: Platform.targetLabel(id), color: .secondary)
                    }
                }
            }
            Text(app.t(app.buildDeclaredTargets().isEmpty ? "build.catalog_hint" : "build.declared_hint"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func choiceRow(_ choice: TargetChoice) -> some View {
        TargetChoiceRow(
            choice: choice,
            isOn: app.buildSelectedTargets.contains(choice.id),
            onToggle: { app.toggleBuildTarget(choice.id, on: $0) }
        )
    }

    // MARK: - Advanced

    private var advancedCard: some View {
        Card {
            SectionHeader(title: app.t("build.advanced_mode"))
            FormField(app.t("build.profile")) {
                Picker("", selection: Binding(get: { app.buildProfile }, set: { app.buildProfile = $0 })) {
                    Text(app.t("build.profile_local", zh: "本地 (local)", en: "Local (local)")).tag("local")
                    Text(app.t("build.profile_ci", zh: "CI (ci)", en: "CI (ci)")).tag("ci")
                }
                .labelsHidden()
                .frame(maxWidth: 220, alignment: .leading)
            }
            Divider()
            SectionHeader(
                title: app.t("build.resign"),
                subtitle: app.t("build.resign_hint", zh: "仅重跑签名阶段，不重新编译。", en: "Re-run only the signing stage without recompiling.")
            )
            FormField(app.t("build.resign_target", zh: "目标", en: "Target")) {
                TextField("android", text: $resignTarget)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 220)
            }
            FormField(app.t("build.resign_input", zh: "输入产物（可选）", en: "Input artifact (optional)")) {
                HStack(spacing: 8) {
                    TextField("", text: $resignInput)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                    Button(app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                        if let url = FileDialogs.chooseFile(title: app.t("build.resign_input", zh: "输入产物（可选）", en: "Input artifact (optional)")) {
                            resignInput = url.path
                        }
                    }
                }
            }
            FormField(app.t("build.resign_out", zh: "输出路径（可选）", en: "Output path (optional)")) {
                TextField("", text: $resignOut)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
            }
            FormField(app.t("signing.credential_ref")) {
                TextField("", text: $resignCredential)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 360)
            }
            Button(app.t("build.resign_run", zh: "执行重签", en: "Run re-sign")) {
                runResign()
            }
            .disabled(app.tasks.isRunning || resignTarget.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
    }

    private func runResign() {
        guard let project = app.project else { return }
        let request = CommandArgs.RetrySignRequest(
            config: project.configPath.path,
            target: resignTarget,
            input: emptyToNil(resignInput),
            out: emptyToNil(resignOut),
            credential: emptyToNil(resignCredential),
            workspace: project.summary.isWorkspace && app.buildWorkspaceMember == nil,
            app: project.summary.isWorkspace ? app.buildWorkspaceMember : nil
        )
        _ = app.runCommand(title: "polypack retry sign", args: CommandArgs.retrySignArgs(request), cwd: project.root)
    }

    // MARK: - Progress

    private var progressCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("build.progress", zh: "构建进度", en: "Build progress"))
                Spacer()
                if app.build.cachedHits + app.build.cachedMisses > 0 {
                    StatusBadge(text: "\(app.t("build.cache_hit")) \(app.build.cachedHits)", color: Brand.green)
                    StatusBadge(text: "\(app.t("build.cache_miss")) \(app.build.cachedMisses)", color: .secondary)
                }
                if let outcome = app.build.outcome {
                    if outcome.status == .cancelled {
                        StatusBadge(text: app.t("state.cancelled"), systemImage: "slash.circle", color: .secondary)
                    } else {
                        let state = TaskRunState.from(outcome.status)
                        StatusBadge(text: app.stateLabel(state), systemImage: stateIcon(state), color: stateColor(state))
                    }
                }
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: 8, alignment: .leading)], alignment: .leading, spacing: 6) {
                ForEach(BuildStage.order, id: \.self) { stage in
                    stageChip(stage, status: app.build.stages[stage] ?? .pending)
                }
            }
            if let outcome = app.build.outcome, outcome.status == .cancelled {
                InlineNotice(text: app.t("build.cancelled_hint"), tone: .info)
            }
            if !app.build.targets.isEmpty {
                Divider()
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(app.build.targets.indices, id: \.self) { index in
                        targetRow(app.build.targets[index])
                    }
                }
            }
        }
    }

    private func stageChip(_ stage: String, status: StageStatus) -> some View {
        HStack(spacing: 6) {
            Image(systemName: stageStatusIcon(status)).foregroundStyle(stageStatusColor(status))
            VStack(alignment: .leading, spacing: 0) {
                Text(app.t(BuildStage.labelKey(stage))).font(.caption.weight(.medium))
                Text(stageStatusText(status, app: app)).font(.caption2).foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 5)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 6))
    }

    private func targetRow(_ target: TargetState) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 6) {
                Image(systemName: targetIcon(target.phase, running: app.buildRunning)).foregroundStyle(targetColor(target.phase, running: app.buildRunning))
                Text(Platform.targetLabel(target.id)).font(.callout.weight(.medium))
                Text(target.id).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                Text(app.t(target.phase.labelKey)).font(.caption).foregroundStyle(targetColor(target.phase, running: app.buildRunning))
                if let cached = target.compileCached {
                    StatusBadge(text: app.t(cached ? "build.cache_hit" : "build.cache_miss"), color: cached ? Brand.green : .secondary)
                }
                if let cached = target.bundleCached {
                    StatusBadge(text: app.t(cached ? "build.cache_hit" : "build.cache_miss"), color: cached ? Brand.green : .secondary)
                }
                if let format = target.format, !format.isEmpty {
                    StatusBadge(text: format, color: Brand.cyan)
                }
                if let bytes = target.bytes, bytes > 0 {
                    Text(Platform.formatBytes(bytes)).font(.caption).foregroundStyle(.secondary)
                }
            }
            if let profile = target.signedProfile, !profile.isEmpty {
                Text("\(app.t("build.signed_with", zh: "签名配置", en: "Signed with")): \(profile)")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            if !target.verifyResults.isEmpty {
                HStack(spacing: 6) {
                    ForEach(target.verifyResults.indices, id: \.self) { index in
                        let result = target.verifyResults[index]
                        StatusBadge(
                            text: result.checker,
                            systemImage: result.ok ? "checkmark.circle.fill" : "xmark.octagon.fill",
                            color: result.ok ? Brand.green : Brand.rose
                        )
                    }
                }
            }
            if let reason = target.skippedReason, !reason.isEmpty {
                Text("\(app.t("state.skipped")): \(reason)")
                    .font(.caption)
                    .foregroundStyle(Brand.amber)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let failure = target.failure {
                Text(failureText(failure))
                    .font(.caption)
                    .foregroundStyle(Brand.rose)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let budget = target.budget, budget.exceeded {
                Text(app.t(
                    "build.budget_exceeded",
                    zh: "超出体积预算：\(Platform.formatBytes(budget.bytes)) / \(Platform.formatBytes(budget.limit))",
                    en: "Over size budget: \(Platform.formatBytes(budget.bytes)) / \(Platform.formatBytes(budget.limit))"
                ))
                .font(.caption)
                .foregroundStyle(Brand.amber)
            }
        }
    }

    // MARK: - Warnings / artifacts / published / logs

    private var warningsCard: some View {
        Card {
            SectionHeader(title: app.t("build.warnings", zh: "告警", en: "Warnings"))
            VStack(alignment: .leading, spacing: 6) {
                ForEach(app.build.warnings.indices, id: \.self) { index in
                    let warning = app.build.warnings[index]
                    HStack(alignment: .top, spacing: 6) {
                        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Brand.amber).padding(.top, 1)
                        VStack(alignment: .leading, spacing: 1) {
                            if !warning.stage.isEmpty {
                                Text(app.t(BuildStage.labelKey(warning.stage))).font(.caption.weight(.medium))
                            }
                            Text(warning.message).font(.caption).fixedSize(horizontal: false, vertical: true)
                        }
                        Spacer(minLength: 0)
                    }
                }
            }
        }
    }

    private var artifactsCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("build.artifacts"))
                Spacer()
                Button(app.t("build.reveal_output", zh: "打开产物目录", en: "Open artifact folder")) {
                    if let project = app.project {
                        app.reveal(path: Platform.artifactsDir(project.root))
                    }
                }
                .controlSize(.small)
            }
            VStack(alignment: .leading, spacing: 8) {
                ForEach(app.build.artifacts.indices, id: \.self) { index in
                    artifactRow(app.build.artifacts[index])
                }
            }
        }
    }

    private func artifactRow(_ item: ArtifactItem) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: "shippingbox.fill").foregroundStyle(Brand.cyan)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(Platform.targetLabel(item.target.isEmpty ? "?" : item.target)).font(.callout.weight(.medium))
                    if !item.target.isEmpty {
                        Text(item.target).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                    }
                    if !item.format.isEmpty {
                        StatusBadge(text: item.format, color: Brand.cyan)
                    }
                    if item.bytes > 0 {
                        Text(Platform.formatBytes(item.bytes)).font(.caption).foregroundStyle(.secondary)
                    }
                }
                if let path = item.path, !path.isEmpty {
                    Text(path)
                        .font(.system(.caption2, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                        .textSelection(.enabled)
                }
            }
            Spacer(minLength: 0)
            if let path = item.path, !path.isEmpty {
                Button(app.t("common.reveal_in_finder", zh: "在访达中显示", en: "Reveal in Finder")) {
                    app.revealArtifact(path)
                }
                .controlSize(.small)
            }
        }
    }

    private var publishedCard: some View {
        Card {
            SectionHeader(title: app.t("publish.title"))
            VStack(alignment: .leading, spacing: 4) {
                ForEach(app.build.published.indices, id: \.self) { index in
                    let item = app.build.published[index]
                    HStack(spacing: 8) {
                        StatusBadge(text: item.channel, color: Brand.cyan)
                        Text(item.submission)
                            .font(.system(.caption, design: .monospaced))
                            .textSelection(.enabled)
                    }
                }
            }
        }
    }

    private var logCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("build.event_stream"))
                Spacer()
                Button(app.t("app.copy_logs", zh: "复制日志", en: "Copy log")) {
                    app.copyToPasteboard(app.build.logs.joined(separator: "\n"))
                }
                .controlSize(.small)
            }
            LogPane(lines: app.build.logs, maxHeight: 240, emptyText: app.t("state.idle"))
        }
    }
}
