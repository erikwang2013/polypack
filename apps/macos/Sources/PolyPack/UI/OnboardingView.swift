import SwiftUI

struct OnboardingView: View {
    @EnvironmentObject private var app: AppModel
    @State private var step = 0

    private let stepKeys = [
        "onboarding.step_env",
        "onboarding.step_project",
        "onboarding.step_targets",
        "onboarding.step_done"
    ]

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    stepContent
                }
                .padding(24)
                .frame(maxWidth: 920, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
            Divider()
            footer
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(nsColor: .windowBackgroundColor))
    }

    // MARK: - Chrome

    private var header: some View {
        HStack(alignment: .center, spacing: 14) {
            Image(systemName: "shippingbox.fill")
                .font(.system(size: 28))
                .foregroundStyle(Brand.cyan)
            VStack(alignment: .leading, spacing: 4) {
                Text("PolyPack").font(.title2.bold())
                if step == 0 {
                    Text(app.t("onboarding.welcome_title"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer()
            stepIndicator
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 16)
    }

    private var stepIndicator: some View {
        HStack(spacing: 6) {
            ForEach(stepKeys.indices, id: \.self) { index in
                Text(app.t(stepKeys[index]))
                    .font(.caption.weight(index == step ? .semibold : .regular))
                    .foregroundStyle(index == step ? Brand.cyan : .secondary)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(index == step ? Brand.cyan.opacity(0.12) : Color.clear, in: Capsule())
            }
        }
    }

    private var footer: some View {
        HStack(spacing: 10) {
            Button(app.t("onboarding.skip")) { finish(skip: true) }
                .buttonStyle(.borderless)
            Spacer()
            if step > 0 {
                Button(app.t("common.back")) { step -= 1 }
                    .keyboardShortcut(.cancelAction)
            }
            if step < 3 {
                Button(app.t("common.next")) { step += 1 }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
            } else {
                Button(app.t("onboarding.finish_build")) { finish(skip: false) }
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 12)
    }

    @ViewBuilder
    private var stepContent: some View {
        switch step {
        case 0: envStep
        case 1: projectStep
        case 2: targetsStep
        default: doneStep
        }
    }

    // MARK: - Step 1: environment

    private var envStep: some View {
        VStack(alignment: .leading, spacing: 12) {
            InlineNotice(text: app.t("onboarding.env_continue_hint"), systemImage: "info.circle", tone: .info)
            if app.doctorRunning {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(app.t("toolbox.doctor_running", zh: "正在检测环境…", en: "Checking environment…"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            } else if let error = app.doctorError, app.doctor == nil {
                ErrorCard(problem: error, onRetry: { app.runDoctor() })
            } else if let doctor = app.doctor {
                HStack(spacing: 8) {
                    StatusBadge(
                        text: app.t("onboarding.env_found", zh: "已找到 \(doctor.summary.found) 项", en: "\(doctor.summary.found) found"),
                        systemImage: "checkmark.circle",
                        color: Brand.green
                    )
                    if doctor.summary.missing > 0 {
                        StatusBadge(
                            text: app.t("onboarding.env_missing", zh: "缺少 \(doctor.summary.missing) 项", en: "\(doctor.summary.missing) missing"),
                            systemImage: "exclamationmark.triangle",
                            color: Brand.amber
                        )
                    }
                    Button(app.t("common.recheck")) { app.runDoctor() }
                        .controlSize(.small)
                }
                Card {
                    if doctor.probes.isEmpty {
                        Text(app.t("toolbox.no_probes", zh: "没有探测结果。", en: "No probe results."))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                    } else {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(orderedProbes(doctor), id: \.id) { probe in
                                ProbeStatusRow(probe: probe)
                            }
                        }
                    }
                }
            } else {
                Button(app.t("common.recheck")) { app.runDoctor() }
            }
        }
    }

    private func orderedProbes(_ doctor: DoctorReport) -> [ProbeItem] {
        let missingIds = Platform.missingPriority(probes: doctor.probes)
        var missing: [ProbeItem] = []
        for id in missingIds {
            if let probe = doctor.probes.first(where: { $0.id == id }), !missing.contains(where: { $0.id == id }) {
                missing.append(probe)
            }
        }
        let found = doctor.probes.filter { $0.found != nil }.sorted { $0.id < $1.id }
        return missing + found
    }

    // MARK: - Step 2: project

    private var projectStep: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let project = app.project {
                Card {
                    HStack(alignment: .top, spacing: 10) {
                        Image(systemName: "checkmark.seal.fill").foregroundStyle(Brand.green)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(projectLabel(project)).font(.headline)
                            Text(project.configPath.path)
                                .font(.system(.caption, design: .monospaced))
                                .foregroundStyle(.secondary)
                                .textSelection(.enabled)
                            HStack(spacing: 6) {
                                StatusBadge(
                                    text: project.summary.isWorkspace ? app.t("project.workspace") : app.t("project.kind"),
                                    systemImage: project.summary.isWorkspace ? "square.stack.3d.up" : "shippingbox",
                                    color: Brand.cyan
                                )
                                if !project.summary.declaredTargets.isEmpty {
                                    StatusBadge(
                                        text: project.summary.declaredTargets.joined(separator: ", "),
                                        systemImage: "square.grid.2x2",
                                        color: .secondary
                                    )
                                }
                            }
                        }
                        Spacer()
                    }
                }
                validationBlock
            }
            if let error = app.projectError {
                ErrorCard(problem: error)
            }
            HStack(alignment: .top, spacing: 12) {
                projectCard(
                    icon: "plus.app",
                    title: app.t("onboarding.project_new"),
                    subtitle: app.t("new_project.template_app_subtitle", zh: "全栈示例应用（app 模板）", en: "Full-stack sample app (app template)"),
                    badge: nil,
                    action: { app.newProjectTemplate = .app; app.showNewProjectSheet = true }
                )
                projectCard(
                    icon: "folder",
                    title: app.t("onboarding.project_open"),
                    subtitle: app.t("onboarding.project_open_subtitle", zh: "选择含 polypack.toml 的文件夹", en: "Pick a folder containing polypack.toml"),
                    badge: nil,
                    action: { app.openProjectPanel() }
                )
                projectCard(
                    icon: "applewatch",
                    title: app.t("onboarding.project_watch", zh: "新建 watchOS 伴生应用", en: "New watchOS companion"),
                    subtitle: app.t("new_project.template_watchos_subtitle", zh: "实验模板（watchos），需要 Xcode", en: "Experimental template (watchos); requires Xcode"),
                    badge: app.t("state.experimental"),
                    action: { app.newProjectTemplate = .watchos; app.showNewProjectSheet = true }
                )
            }
            Text(app.t("onboarding.drag_hint", zh: "也可以把工程文件夹或 polypack.toml 直接拖进窗口。", en: "You can also drag a project folder or polypack.toml into the window."))
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private func projectCard(icon: String, title: String, subtitle: String, badge: String?, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Card {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 6) {
                        Image(systemName: icon).foregroundStyle(Brand.cyan)
                        if let badge = badge {
                            StatusBadge(text: badge, color: Brand.amber)
                        }
                        Spacer(minLength: 0)
                    }
                    Text(title).font(.callout.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
                    Text(subtitle).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity, minHeight: 78, alignment: .topLeading)
            }
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private var validationBlock: some View {
        if app.validationRunning {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(app.t("onboarding.validating", zh: "正在校验配置…", en: "Validating config…"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        } else if let validation = app.validation {
            VStack(alignment: .leading, spacing: 6) {
                StatusBadge(
                    text: validation.valid ? app.t("project.valid") : app.t("project.invalid"),
                    systemImage: validation.valid ? "checkmark.seal.fill" : "xmark.octagon.fill",
                    color: validation.valid ? Brand.green : Brand.rose
                )
                if !validation.errors.isEmpty {
                    Card {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(validation.errors.indices, id: \.self) { index in
                                configErrorRow(validation.errors[index])
                            }
                        }
                    }
                }
            }
        } else if let error = app.validationError {
            ErrorCard(problem: error, onRetry: { app.validateProject() })
        }
    }

    // MARK: - Step 3: targets

    private var targetsStep: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(app.t("onboarding.targets_hint")).font(.callout).foregroundStyle(.secondary)
            if app.project == nil {
                InlineNotice(text: app.t("build.no_project"), tone: .warning)
                Button(app.t("onboarding.go_project", zh: "返回选择工程", en: "Back to project")) { step = 1 }
                    .controlSize(.small)
            } else if app.project?.summary.isWorkspace == true {
                InlineNotice(text: app.t("build.workspace_hint"), tone: .info)
                let members = app.workspaceChoices()
                if members.isEmpty {
                    Text(app.t("onboarding.no_members", zh: "工作区没有可用成员。", en: "The workspace has no usable members."))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                } else {
                    Picker(app.t("build.member_label", zh: "成员", en: "Member"), selection: Binding(get: { app.buildWorkspaceMember ?? "" }, set: { app.setWorkspaceMember($0.isEmpty ? nil : $0) })) {
                        Text(app.t("build.workspace_all", zh: "全部成员", en: "All members")).tag("")
                        ForEach(members) { member in
                            Text(member.raw).tag(member.id)
                        }
                    }
                    .frame(maxWidth: 360)
                    if app.buildWorkspaceMember != nil {
                        if app.buildMemberConfigMissing() {
                            InlineNotice(text: app.t("build.member_config_missing", zh: "无法读取成员配置 polypack.toml。", en: "Cannot read the member's polypack.toml."), tone: .danger)
                        } else {
                            choicesList(app.buildChoices())
                        }
                    }
                }
            } else if app.catalogLoading && app.buildChoices().isEmpty {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(app.t("common.loading")).font(.callout).foregroundStyle(.secondary)
                }
            } else {
                choicesList(app.buildChoices())
            }
        }
    }

    @ViewBuilder
    private func choicesList(_ choices: [TargetChoice]) -> some View {
        if choices.isEmpty {
            InlineNotice(text: app.t("build.no_targets_available"), tone: .warning)
        } else {
            Card {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(choices, id: \.id) { choice in
                        TargetChoiceRow(
                            choice: choice,
                            isOn: app.buildSelectedTargets.contains(choice.id),
                            onToggle: { app.toggleBuildTarget(choice.id, on: $0) }
                        )
                    }
                }
            }
            if let blocker = app.buildStartBlocker() {
                Text(blocker).font(.caption).foregroundStyle(Brand.amber)
            }
        }
    }

    // MARK: - Step 4: done

    private var doneStep: some View {
        VStack(alignment: .leading, spacing: 12) {
            Card {
                InfoRow(label: app.t("project.info_title"), value: projectLabel(app.project))
                InfoRow(label: app.t("new_project.location", zh: "保存位置", en: "Save location"), value: app.project?.root.path ?? "—", mono: true)
                InfoRow(label: app.t("project.config_path"), value: app.project?.configPath.path ?? "—", mono: true)
                InfoRow(label: app.t("build.choose_targets"), value: targetsSummary)
                InfoRow(label: app.t("onboarding.output_label", zh: "构建产物目录", en: "Artifact output"), value: outputDir, mono: true)
                InfoRow(label: app.t("home.env_health"), value: envSummary)
            }
            InlineNotice(
                text: app.t(
                    "onboarding.done_hint",
                    zh: "之后可随时从左侧切换页面；配置可在工程页查看，或用编辑器修改 polypack.toml。",
                    en: "You can switch pages from the sidebar anytime; view config on the Project page or edit polypack.toml in your editor."
                ),
                systemImage: "info.circle",
                tone: .info
            )
        }
    }

    private var targetsSummary: String {
        guard app.project != nil else { return "—" }
        if app.project?.summary.isWorkspace == true {
            if let member = app.buildWorkspaceMember {
                if app.buildMemberConfigMissing() { return "[\(member)] —" }
                if app.buildAllReachable { return "[\(member)] " + app.t("build.all_reachable", zh: "全部可达目标", en: "All reachable targets") }
                let ids = app.orderedSelectedBuildTargets()
                return "[\(member)] " + (ids.isEmpty ? app.t("build.no_targets_selected") : ids.joined(separator: ", "))
            }
            return app.t("build.workspace_all", zh: "全部成员", en: "All members")
        }
        if app.buildAllReachable { return app.t("build.all_reachable", zh: "全部可达目标", en: "All reachable targets") }
        let ids = app.orderedSelectedBuildTargets()
        return ids.isEmpty ? app.t("build.no_targets_selected") : ids.joined(separator: ", ")
    }

    private var outputDir: String {
        guard let project = app.project else { return "—" }
        return Platform.artifactsDir(project.root).path
    }

    private var envSummary: String {
        guard let doctor = app.doctor else { return "—" }
        return app.t(
            "onboarding.env_summary",
            zh: "已找到 \(doctor.summary.found) / 共 \(doctor.summary.probes) 项",
            en: "\(doctor.summary.found) of \(doctor.summary.probes) found"
        )
    }

    // MARK: - Helpers

    private func projectLabel(_ project: OpenedProject?) -> String {
        guard let project = project else { return "—" }
        if project.summary.isWorkspace {
            return "\(project.root.lastPathComponent) (\(app.t("project.workspace")))"
        }
        return project.summary.packageName.isEmpty ? project.root.lastPathComponent : project.summary.packageName
    }

    private func finish(skip: Bool) {
        app.updateSettings { $0.onboardingDone = true }
        if skip || app.project == nil {
            app.page = .home
            return
        }
        app.page = .build
        if app.canStartBuild {
            app.startBuild()
        }
    }
}
