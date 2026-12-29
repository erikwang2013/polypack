import SwiftUI

struct HistoryView: View {
    @EnvironmentObject private var app: AppModel

    var body: some View {
        PageScaffold(title: app.t("history.title")) {
            if let project = app.project {
                toolbarCard(project)
                if let error = app.historyError {
                    InlineNotice(text: Redact.scrubSecrets(error), systemImage: "exclamationmark.triangle", tone: .danger)
                }
                if app.historyGroups.isEmpty {
                    EmptyState(
                        systemImage: "clock.arrow.circlepath",
                        title: app.t("history.empty"),
                        message: app.t("history.empty_hint", zh: "完成一次构建后，记录会显示在这里。", en: "Records appear here after your first build.")
                    )
                } else {
                    VStack(alignment: .leading, spacing: 12) {
                        ForEach(app.historyGroups.indices, id: \.self) { index in
                            groupCard(app.historyGroups[index])
                        }
                    }
                }
            } else {
                EmptyState(
                    systemImage: "clock.arrow.circlepath",
                    title: app.t("history.no_project"),
                    message: app.t("project.no_project_hint"),
                    actionTitle: app.t("header.open_project"),
                    action: { app.openProjectPanel() }
                )
            }
        }
    }

    // MARK: - Toolbar

    private func toolbarCard(_ project: OpenedProject) -> some View {
        Card {
            HStack(spacing: 10) {
                if app.historyScoped.workspace {
                    Picker(
                        app.t("history.member", zh: "成员", en: "Member"),
                        selection: Binding(
                            get: { app.historyMemberFilter ?? "" },
                            set: { app.setHistoryMemberFilter($0.isEmpty ? nil : $0) }
                        )
                    ) {
                        Text(app.t("history.all_members", zh: "全部成员", en: "All members")).tag("")
                        ForEach(app.historyScoped.members, id: \.id) { member in
                            Text(member.id).tag(member.id)
                        }
                    }
                    .frame(maxWidth: 200)
                }
                Picker(
                    app.t("history.filter_target"),
                    selection: Binding(
                        get: { app.historyTargetFilter ?? "" },
                        set: { app.setHistoryTargetFilter($0.isEmpty ? nil : $0) }
                    )
                ) {
                    Text(app.t("history.all_targets", zh: "全部目标", en: "All targets")).tag("")
                    ForEach(app.historyAvailableTargets(), id: \.self) { target in
                        Text(Platform.targetLabel(target)).tag(target)
                    }
                }
                .frame(maxWidth: 200)
                Toggle(
                    app.t("history.auto_refresh"),
                    isOn: Binding(get: { app.historyAutoRefresh }, set: { app.historyAutoRefresh = $0 })
                )
                Spacer()
                Button(app.t("common.refresh")) {
                    app.refreshHistory(force: true)
                }
                .controlSize(.small)
                Button(app.t("history.open_file")) {
                    app.reveal(path: HistoryService.historyPath(project.root))
                }
                .controlSize(.small)
            }
            HStack(spacing: 6) {
                InfoRow(label: app.t("history.file", zh: "历史文件", en: "History file"), value: HistoryService.historyPath(project.root).path, mono: true)
            }
            if app.historyScoped.skipped > 0 {
                StatusBadge(
                    text: app.t(
                        "history.skipped_lines",
                        zh: "已跳过 \(app.historyScoped.skipped) 行无法解析的记录",
                        en: "Skipped \(app.historyScoped.skipped) unparseable line(s)"
                    ),
                    systemImage: "exclamationmark.triangle",
                    color: Brand.amber
                )
            }
        }
    }

    // MARK: - Group card

    private func groupCard(_ group: TargetGroup) -> some View {
        Card {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: historyStatusIcon(group.latestStatus))
                    .foregroundStyle(historyStatusColor(group.latestStatus))
                Text(Platform.targetLabel(group.target)).font(.headline)
                Text(group.target).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                StatusBadge(
                    text: app.t(historyStatusKey(group.latestStatus)),
                    systemImage: historyStatusIcon(group.latestStatus),
                    color: historyStatusColor(group.latestStatus)
                )
                if let member = group.latestMember, !member.isEmpty {
                    StatusBadge(text: member, color: Brand.cyan)
                }
                if let code = group.errorCode, !code.isEmpty {
                    Text(code)
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(Brand.rose)
                        .textSelection(.enabled)
                }
                Spacer()
            }
            HStack(spacing: 8) {
                Text(HistoryService.formatTimestampLocalUTC(group.latestTs))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Text(HistoryService.formatDuration(group.latestDurationMs))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if group.successCount > 0 {
                    StatusBadge(text: "\(app.t("history.status_success")) \(group.successCount)", color: Brand.green)
                }
                if group.warningCount > 0 {
                    StatusBadge(text: "\(app.t("history.status_warning")) \(group.warningCount)", color: Brand.amber)
                }
                if group.failureCount > 0 {
                    StatusBadge(text: "\(app.t("history.status_failed")) \(group.failureCount)", color: Brand.rose)
                }
                Spacer()
            }
            artifactRow(group)
            if !group.recent.isEmpty {
                Divider()
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(group.recent.indices, id: \.self) { index in
                        let item = group.recent[index]
                        HStack(spacing: 6) {
                            Image(systemName: historyStatusIcon(item.record.status))
                                .foregroundStyle(historyStatusColor(item.record.status))
                                .imageScale(.small)
                            if let member = item.member, !member.isEmpty {
                                StatusBadge(text: member, color: Brand.cyan)
                            }
                            Text(app.t(historyStatusKey(item.record.status)))
                                .font(.caption)
                                .foregroundStyle(historyStatusColor(item.record.status))
                            Text(HistoryService.formatTimestampLocalUTC(item.record.ts))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            Text(HistoryService.formatDuration(item.record.durationMs))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            if let code = item.record.errorCode, !code.isEmpty {
                                Text(code)
                                    .font(.system(.caption2, design: .monospaced))
                                    .foregroundStyle(Brand.rose)
                            }
                            Spacer(minLength: 0)
                        }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func artifactRow(_ group: TargetGroup) -> some View {
        if let artifact = group.artifact, !artifact.isEmpty {
            if artifact == HistoryService.redactedPath {
                HStack(spacing: 6) {
                    StatusBadge(text: app.t("history.redacted", zh: "路径已脱敏", en: "Path redacted"), systemImage: "eye.slash", color: .secondary)
                    Text(app.t("history.redacted_hint", zh: "历史记录中的产物路径在工程目录之外，已隐藏。", en: "The artifact path lay outside the project and was hidden."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            } else {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: "shippingbox").foregroundStyle(Brand.cyan).imageScale(.small)
                    Text(artifact)
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .textSelection(.enabled)
                    Button(app.t("common.reveal_in_finder", zh: "在访达中显示", en: "Reveal in Finder")) {
                        app.revealArtifact(artifact, root: group.latestRoot)
                    }
                    .controlSize(.small)
                    Spacer(minLength: 0)
                }
            }
        }
        if let digest = group.artifactDigest, !digest.isEmpty {
            HStack(spacing: 6) {
                Text(app.t("build.artifact_digest")).font(.caption).foregroundStyle(.secondary)
                Text(digest)
                    .font(.system(.caption2, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
                Button(app.t("common.copy", zh: "复制", en: "Copy")) {
                    app.copyToPasteboard(digest)
                }
                .controlSize(.small)
            }
        }
    }
}
