import SwiftUI

struct VerifyView: View {
    @EnvironmentObject private var app: AppModel

    var body: some View {
        PageScaffold(title: app.t("verify.title")) {
            if app.project == nil {
                EmptyState(
                    systemImage: "checkmark.shield",
                    title: app.t("build.no_project"),
                    message: app.t("project.no_project_hint"),
                    actionTitle: app.t("header.open_project"),
                    action: { app.openProjectPanel() }
                )
            } else {
                controlsCard
                if let error = app.verifyError {
                    ErrorCard(problem: error, onRetry: { app.startVerify(withSbom: app.verifyOptions.sbom) })
                }
                if !app.verify.targets.isEmpty || app.verify.outcome != nil {
                    resultsCard
                }
                if !app.verify.warnings.isEmpty {
                    noticesCard(title: app.t("build.warnings", zh: "告警", en: "Warnings"), items: app.verify.warnings, tone: .warning)
                }
                if !app.verify.sbomNotes.isEmpty {
                    noticesCard(title: "SBOM", items: app.verify.sbomNotes, tone: .info)
                }
                if app.verifyRunning && app.verify.targets.isEmpty {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text(app.t("build.running")).font(.callout).foregroundStyle(Brand.cyan)
                    }
                }
                if !app.verify.logs.isEmpty {
                    logCard
                }
            }
        }
    }

    // MARK: - Controls

    private var controlsCard: some View {
        Card {
            SectionHeader(title: app.t("verify.title"), subtitle: app.t("verify.run"))
            if app.project?.summary.isWorkspace == true {
                workspaceScope
            } else {
                singleScope
            }
            Divider()
            Toggle(
                app.t("verify.reproducible"),
                isOn: Binding(get: { app.verifyOptions.reproducible }, set: { app.verifyOptions.reproducible = $0 })
            )
            Text(app.t("verify.reproducible_hint"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Toggle(
                app.t("verify.allow_skipped"),
                isOn: Binding(get: { app.verifyOptions.allowSkipped }, set: { app.verifyOptions.allowSkipped = $0 })
            )
            Text(app.t("verify.sbom_note"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Text(app.t("verify.skipped_note"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 8) {
                if app.verifyRunning {
                    ProgressView().controlSize(.small)
                    Button(app.t("common.cancel")) { app.cancelVerify() }
                } else {
                    Button(app.t("verify.run")) { app.startVerify(withSbom: false) }
                        .buttonStyle(.borderedProminent)
                        .disabled(!app.canStartVerify)
                    Button(app.t("verify.sbom_generate")) { app.startVerify(withSbom: true) }
                        .disabled(!app.canStartVerify)
                    Button(app.t("verify.open_sbom", zh: "打开 SBOM 目录", en: "Open SBOM folder")) { app.openSBOM() }
                        .disabled(app.verify.targets.isEmpty)
                }
                if app.tasks.isRunning && !app.verifyRunning {
                    Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
        }
    }

    private var workspaceScope: some View {
        VStack(alignment: .leading, spacing: 8) {
            Picker(
                app.t("verify.scope", zh: "校验范围", en: "Scope"),
                selection: Binding(
                    get: { app.verifyScopeMember ?? "" },
                    set: { app.verifyScopeMember = $0.isEmpty ? nil : $0 }
                )
            ) {
                Text(app.t("verify.scope_all", zh: "全部成员（--workspace）", en: "All members (--workspace)")).tag("")
                ForEach(app.workspaceChoices()) { member in
                    Text(member.raw).tag(member.id)
                }
            }
            .frame(maxWidth: 360)
            InlineNotice(text: app.t("build.workspace_hint"), tone: .info)
        }
    }

    private var singleScope: some View {
        VStack(alignment: .leading, spacing: 6) {
            if app.catalogLoading && app.verifyChoices().isEmpty {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(app.t("common.loading")).font(.callout).foregroundStyle(.secondary)
                }
            } else if app.verifyChoices().isEmpty {
                InlineNotice(text: app.t("build.no_targets_available"), tone: .warning)
            } else {
                ForEach(app.verifyChoices(), id: \.id) { choice in
                    TargetChoiceRow(
                        choice: choice,
                        isOn: app.verifyTargets.contains(choice.id),
                        onToggle: { app.toggleVerifyTarget(choice.id, on: $0) }
                    )
                }
            }
        }
    }

    // MARK: - Results

    private var resultsCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("verify.results", zh: "校验结果", en: "Results"))
                Spacer()
                if let outcome = app.verify.outcome {
                    if outcome.status == .cancelled {
                        StatusBadge(text: app.t("state.cancelled"), systemImage: "slash.circle", color: .secondary)
                    } else {
                        let state = TaskRunState.from(outcome.status)
                        StatusBadge(text: app.stateLabel(state), systemImage: stateIcon(state), color: stateColor(state))
                    }
                }
            }
            if app.verify.targets.isEmpty {
                Text(app.t("build.running")).font(.callout).foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(app.verify.targets.indices, id: \.self) { index in
                        targetBlock(app.verify.targets[index])
                        if index != app.verify.targets.count - 1 { Divider() }
                    }
                }
            }
        }
    }

    private func targetBlock(_ target: TargetVerifyState) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: verdictIcon(target.verdict)).foregroundStyle(verdictColor(target.verdict))
                Text(Platform.targetLabel(target.id)).font(.callout.weight(.semibold))
                Text(target.id).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                StatusBadge(text: verdictText(target.verdict), color: verdictColor(target.verdict))
                if target.hasSbom {
                    StatusBadge(text: "SBOM", color: Brand.cyan)
                }
            }
            if !target.checks.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(target.checks.indices, id: \.self) { index in
                        let check = target.checks[index]
                        HStack(spacing: 6) {
                            Image(systemName: check.ok ? "checkmark.circle.fill" : "xmark.octagon.fill")
                                .foregroundStyle(check.ok ? Brand.green : Brand.rose)
                            Text(check.checker).font(.system(.caption, design: .monospaced))
                            Spacer(minLength: 0)
                            Text(app.t(check.ok ? "verify.pass" : "verify.fail"))
                                .font(.caption)
                                .foregroundStyle(check.ok ? Brand.green : Brand.rose)
                        }
                    }
                }
            }
            if !target.repro.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(target.repro.indices, id: \.self) { index in
                        let repro = target.repro[index]
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                StatusBadge(
                                    text: repro.matched ? app.t("verify.repro_matched", zh: "可复现一致", en: "Reproducible match") : app.t("verify.repro_mismatch", zh: "可复现不一致", en: "Reproducible mismatch"),
                                    systemImage: repro.matched ? "checkmark.circle.fill" : "xmark.octagon.fill",
                                    color: repro.matched ? Brand.green : Brand.rose
                                )
                                if !repro.format.isEmpty { Text(repro.format).font(.caption).foregroundStyle(.secondary) }
                                if !repro.kind.isEmpty { Text(repro.kind).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary) }
                            }
                            if let digest = repro.digest, !digest.isEmpty {
                                Text(digest).font(.system(.caption2, design: .monospaced)).foregroundStyle(.secondary).textSelection(.enabled).lineLimit(2)
                            }
                            if !repro.mismatches.isEmpty {
                                Text(repro.mismatches.joined(separator: ", "))
                                    .font(.caption)
                                    .foregroundStyle(Brand.rose)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                }
            }
            ForEach(target.skippedReasons.indices, id: \.self) { index in
                HStack(alignment: .top, spacing: 6) {
                    Image(systemName: "minus.circle").foregroundStyle(Brand.amber).padding(.top, 1)
                    Text("\(app.t("state.skipped")): \(target.skippedReasons[index])")
                        .font(.caption)
                        .foregroundStyle(Brand.amber)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            if let failure = target.failure {
                ErrorCard(problem: Problem(
                    code: failure.code,
                    rawMessage: failure.message.isEmpty ? nil : failure.message,
                    rawHint: failure.hint
                ))
            }
        }
    }

    private func verdictIcon(_ verdict: VerifyVerdict) -> String {
        switch verdict {
        case .passed: return "checkmark.seal.fill"
        case .failed: return "xmark.octagon.fill"
        case .skipped: return "minus.circle"
        case .pending: return "circle"
        }
    }

    private func verdictColor(_ verdict: VerifyVerdict) -> Color {
        switch verdict {
        case .passed: return Brand.green
        case .failed: return Brand.rose
        case .skipped: return Brand.amber
        case .pending: return .secondary
        }
    }

    private func verdictText(_ verdict: VerifyVerdict) -> String {
        switch verdict {
        case .passed: return app.t("verify.pass")
        case .failed: return app.t("verify.fail")
        case .skipped: return app.t("state.skipped")
        case .pending: return app.t("verify.pending", zh: "待执行", en: "Pending")
        }
    }

    // MARK: - Notices & logs

    private func noticesCard(title: String, items: [String], tone: NoticeTone) -> some View {
        Card {
            SectionHeader(title: title)
            VStack(alignment: .leading, spacing: 6) {
                ForEach(items.indices, id: \.self) { index in
                    HStack(alignment: .top, spacing: 6) {
                        Image(systemName: tone.defaultIcon).foregroundStyle(tone.color).padding(.top, 1)
                        Text(items[index]).font(.caption).fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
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
                    app.copyToPasteboard(app.verify.logs.joined(separator: "\n"))
                }
                .controlSize(.small)
            }
            LogPane(lines: app.verify.logs, maxHeight: 240, emptyText: app.t("state.idle"))
        }
    }
}
