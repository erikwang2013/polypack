import Foundation
import SwiftUI

struct HomeView: View {
    @EnvironmentObject private var app: AppModel

    private var recents: [(entry: RecentProject, exists: Bool)] { app.recentsWithExistence() }
    private var recentBuilds: [MemberRecord] { app.recentHistoryRecords(limit: 5) }

    var body: some View {
        PageScaffold(title: app.t("nav.home"), subtitle: app.t("onboarding.welcome_title")) {
            heroCard
            if let notice = app.projectNotice {
                InlineNotice(text: notice, tone: .warning)
            }
            if let error = app.projectError {
                ErrorCard(problem: error, onRetry: { app.openProjectPanel() })
            }
            recentProjectsCard
            envHealthCard
            recentBuildsCard
        }
    }

    // MARK: - Hero

    private var heroCard: some View {
        Card {
            HStack(alignment: .center, spacing: 14) {
                Image(systemName: "shippingbox.fill")
                    .font(.system(size: 34))
                    .foregroundStyle(Brand.cyan)
                VStack(alignment: .leading, spacing: 4) {
                    Text(app.project?.summary.packageName.isEmpty == false
                         ? (app.project?.summary.packageName ?? "")
                         : app.t("project.no_project"))
                        .font(.title3.bold())
                    Text(app.project?.configPath.path ?? app.t("project.no_project_hint"))
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer()
                HStack(spacing: 8) {
                    Button(app.t("home.new_project")) {
                        app.newProjectTemplate = .app
                        app.showNewProjectSheet = true
                    }
                    .buttonStyle(.borderedProminent)
                    Button(app.t("home.continue_build")) {
                        app.page = .build
                    }
                    .disabled(app.project == nil)
                }
            }
        }
    }

    // MARK: - Recent projects

    private var recentProjectsCard: some View {
        Card {
            SectionHeader(title: app.t("home.recent_projects"))
            if recents.isEmpty {
                Text(app.t("home.no_recent"))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(recents.indices, id: \.self) { index in
                        recentRow(recents[index].entry, exists: recents[index].exists)
                        if index != recents.count - 1 { Divider() }
                    }
                }
            }
        }
    }

    private func recentRow(_ entry: RecentProject, exists: Bool) -> some View {
        HStack(spacing: 8) {
            Button {
                app.openRecent(entry, record: true)
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: entry.config ? "doc.text" : "folder")
                        .foregroundStyle(Brand.cyan)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(rowTitle(entry))
                            .font(.callout.weight(.medium))
                            .lineLimit(1)
                            .truncationMode(.middle)
                        Text(entry.path)
                            .font(.system(.caption2, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!exists)
            if !exists {
                StatusBadge(text: app.t("home.path_missing"), systemImage: "questionmark.folder", color: Brand.amber)
                Button(app.t("home.relocate")) {
                    if entry.config { app.openConfigPanel() } else { app.openProjectPanel() }
                }
                .controlSize(.small)
            }
            Button {
                app.removeRecent(entry)
            } label: {
                Image(systemName: "trash")
            }
            .buttonStyle(.borderless)
            .controlSize(.small)
            .help(app.t("common.remove"))
        }
        .padding(.vertical, 4)
    }

    private func rowTitle(_ entry: RecentProject) -> String {
        if entry.config {
            return URL(fileURLWithPath: entry.path).lastPathComponent
        }
        return URL(fileURLWithPath: entry.path).lastPathComponent
    }

    // MARK: - Environment health

    private var envHealthCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("home.env_health"))
                Spacer()
                Button(app.t("common.recheck")) { app.runDoctor() }
                    .controlSize(.small)
                    .disabled(app.doctorRunning)
                Button(app.t("nav.toolbox")) { app.page = .toolbox }
                    .controlSize(.small)
            }
            if app.doctorRunning && app.doctor == nil {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(app.t("common.loading")).font(.callout).foregroundStyle(.secondary)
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
                }
                let missingIds = Platform.missingPriority(probes: doctor.probes)
                if missingIds.isEmpty {
                    Text(app.t("home.env_ok", zh: "必需工具均已就绪。", en: "All required tools are available."))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                } else {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(missingIds, id: \.self) { id in
                            missingProbeRow(doctor, id: id)
                        }
                    }
                }
            } else {
                Text(app.t("home.env_unknown", zh: "尚未运行环境检测。", en: "Environment has not been checked yet."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private func missingProbeRow(_ doctor: DoctorReport, id: String) -> some View {
        HStack(alignment: .top, spacing: 6) {
            Image(systemName: "xmark.octagon.fill").foregroundStyle(Brand.rose).padding(.top, 1)
            VStack(alignment: .leading, spacing: 1) {
                Text(id).font(.system(.callout, design: .monospaced))
                if let probe = doctor.probes.first(where: { $0.id == id }),
                   let command = Platform.extractInstallCommand(probe.note ?? "") {
                    Text(command)
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
            }
            Spacer(minLength: 0)
            if let probe = doctor.probes.first(where: { $0.id == id }),
               let command = Platform.extractInstallCommand(probe.note ?? "") {
                Button(app.t("common.copy_command")) {
                    app.copyToPasteboard(command)
                }
                .controlSize(.small)
            }
        }
    }

    // MARK: - Recent builds

    private var recentBuildsCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("home.recent_builds"))
                Spacer()
                Button(app.t("nav.history")) { app.page = .history }
                    .controlSize(.small)
                    .disabled(app.project == nil)
            }
            if app.project == nil {
                Text(app.t("home.no_project_hint"))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else if recentBuilds.isEmpty {
                Text(app.t("home.no_builds"))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(recentBuilds.indices, id: \.self) { index in
                        buildRow(recentBuilds[index])
                        if index != recentBuilds.count - 1 { Divider() }
                    }
                }
            }
        }
    }

    private func buildRow(_ item: MemberRecord) -> some View {
        HStack(spacing: 8) {
            Image(systemName: historyStatusIcon(item.record.status))
                .foregroundStyle(historyStatusColor(item.record.status))
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text(Platform.targetLabel(item.record.target)).font(.callout.weight(.medium))
                    if let member = item.member {
                        StatusBadge(text: member, color: Brand.cyan)
                    }
                    if let code = item.record.errorCode, !code.isEmpty {
                        Text(code).font(.system(.caption2, design: .monospaced)).foregroundStyle(Brand.rose)
                    }
                }
                Text("\(HistoryService.formatTimestampLocalUTC(item.record.ts)) · \(HistoryService.formatDuration(item.record.durationMs))")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Text(app.t(historyStatusKey(item.record.status)))
                .font(.caption)
                .foregroundStyle(historyStatusColor(item.record.status))
            if let artifact = item.record.artifact, !artifact.isEmpty {
                Button(app.t("history.reveal", zh: "在访达中显示", en: "Reveal")) {
                    app.revealArtifact(artifact, root: item.root)
                }
                .controlSize(.small)
            }
        }
        .padding(.vertical, 4)
    }
}
