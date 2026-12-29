import SwiftUI
import AppKit

struct ProjectView: View {
    @EnvironmentObject private var app: AppModel

    var body: some View {
        PageScaffold(
            title: app.t("nav.project"),
            subtitle: app.t("project.validate_hint")
        ) {
            if let project = app.project {
                infoCard(project)
                if project.summary.isWorkspace {
                    workspaceCard(project)
                }
                validationCard
                rawConfigCard(project)
            } else {
                if let error = app.projectError {
                    ErrorCard(problem: error, onRetry: { app.openProjectPanel() })
                }
                EmptyState(
                    systemImage: "shippingbox",
                    title: app.t("project.no_project"),
                    message: app.t("project.no_project_hint"),
                    actionTitle: app.t("header.open_project"),
                    action: { app.openProjectPanel() },
                    secondaryTitle: app.t("home.new_project"),
                    secondaryAction: {
                        app.newProjectTemplate = .app
                        app.showNewProjectSheet = true
                    }
                )
            }
        }
    }

    // MARK: - Info

    private func infoCard(_ project: OpenedProject) -> some View {
        Card {
            HStack(alignment: .firstTextBaseline) {
                SectionHeader(
                    title: app.t("project.info_title"),
                    subtitle: project.summary.isWorkspace ? app.t("project.workspace") : nil
                )
                Spacer()
                Button(app.t("project.open_in_editor", zh: "在编辑器中打开配置", en: "Open config in editor")) {
                    app.openProjectConfigInEditor()
                }
                .controlSize(.small)
                Button(app.t("common.reveal_in_finder", zh: "在访达中显示", en: "Reveal in Finder")) {
                    app.reveal(path: project.configPath)
                }
                .controlSize(.small)
            }
            HStack(spacing: 6) {
                StatusBadge(
                    text: project.summary.isWorkspace ? app.t("project.workspace") : app.t("project.kind"),
                    systemImage: project.summary.isWorkspace ? "square.stack.3d.up" : "shippingbox",
                    color: Brand.cyan
                )
                if !project.pluginIds.isEmpty {
                    StatusBadge(
                        text: "\(app.t("plugins.installed")): \(project.pluginIds.joined(separator: ", "))",
                        systemImage: "puzzlepiece.extension",
                        color: Brand.rust
                    )
                }
            }
            InfoRow(label: app.t("project.package_name"), value: project.summary.packageName)
            InfoRow(label: app.t("project.package_version"), value: project.summary.packageVersion)
            InfoRow(label: app.t("project.config_path"), value: project.configPath.path, mono: true)
            InfoRow(label: app.t("project.root"), value: project.root.path, mono: true)
            InfoRow(label: app.t("project.ui_framework"), value: project.summary.uiFramework)
            InfoRow(label: app.t("project.ui_entry"), value: project.summary.uiEntry, mono: true)
            InfoRow(label: app.t("project.core_crate"), value: project.summary.coreCrate, mono: true)
            InfoRow(label: app.t("project.declared_targets"), value: project.summary.declaredTargets.joined(separator: ", "))
        }
    }

    private func workspaceCard(_ project: OpenedProject) -> some View {
        Card {
            SectionHeader(
                title: app.t("project.workspace_members"),
                subtitle: project.summary.workspaceMembers.joined(separator: ", ")
            )
            let members = app.workspaceChoices()
            if members.isEmpty {
                Text(app.t("onboarding.no_members", zh: "工作区没有可用成员。", en: "The workspace has no usable members."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(members) { member in
                        HStack(alignment: .top, spacing: 8) {
                            Image(systemName: member.hasConfig ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                                .foregroundStyle(member.hasConfig ? Brand.green : Brand.amber)
                                .padding(.top, 1)
                            VStack(alignment: .leading, spacing: 2) {
                                HStack(spacing: 6) {
                                    Text(member.id).font(.callout.weight(.medium))
                                    Text(member.raw)
                                        .font(.system(.caption, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                    if !member.hasConfig {
                                        StatusBadge(
                                            text: app.t("build.member_config_missing", zh: "缺少 polypack.toml", en: "polypack.toml missing"),
                                            color: Brand.amber
                                        )
                                    }
                                }
                                Text(member.configPath.path)
                                    .font(.system(.caption2, design: .monospaced))
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                                if !member.declaredTargets.isEmpty {
                                    Text("\(app.t("project.declared_targets")): \(member.declaredTargets.joined(separator: ", "))")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                            Spacer()
                            if member.hasConfig {
                                Button(app.t("common.open_config")) {
                                    NSWorkspace.shared.open(member.configPath)
                                }
                                .controlSize(.small)
                            }
                        }
                        .padding(.vertical, 3)
                    }
                }
            }
        }
    }

    // MARK: - Validation

    private var validationCard: some View {
        Card {
            HStack {
                SectionHeader(title: app.t("project.validation_title"), subtitle: app.t("project.validate_hint"))
                Spacer()
                Button(app.t("project.revalidate", zh: "重新校验", en: "Validate again")) {
                    app.validateProject()
                }
                .controlSize(.small)
                .disabled(app.validationRunning)
            }
            if app.validationRunning {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(app.t("onboarding.validating", zh: "正在校验配置…", en: "Validating config…"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            } else if let validation = app.validation {
                if app.validationStale {
                    InlineNotice(
                        text: app.t("project.validation_stale", zh: "配置可能在打开后发生了变化，建议重新校验。", en: "The config may have changed since it was loaded; validate again."),
                        tone: .warning
                    )
                }
                StatusBadge(
                    text: validation.valid ? app.t("project.valid") : app.t("project.invalid"),
                    systemImage: validation.valid ? "checkmark.seal.fill" : "xmark.octagon.fill",
                    color: validation.valid ? Brand.green : Brand.rose
                )
                if !validation.errors.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(validation.errors.indices, id: \.self) { index in
                            configErrorRow(validation.errors[index])
                        }
                    }
                }
                if !validation.targets.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(app.t("project.reachability", zh: "目标可达性", en: "Target reachability"))
                            .font(.caption.weight(.medium))
                            .foregroundStyle(.secondary)
                        ForEach(validation.targets.indices, id: \.self) { index in
                            let row = validation.targets[index]
                            HStack(alignment: .firstTextBaseline, spacing: 6) {
                                Image(systemName: row.reachable ? "checkmark.circle.fill" : "xmark.circle.fill")
                                    .foregroundStyle(row.reachable ? Brand.green : Brand.amber)
                                Text(Platform.targetLabel(row.id)).font(.callout)
                                Text(row.id).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                                if let reason = row.reason, !reason.isEmpty {
                                    Text(reason).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                                }
                                Spacer(minLength: 0)
                            }
                        }
                    }
                }
            } else if let error = app.validationError {
                ErrorCard(problem: error, onRetry: { app.validateProject() })
            } else {
                Text(app.t("project.validate_row"))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
    }

    // MARK: - Raw config

    private func rawConfigCard(_ project: OpenedProject) -> some View {
        Card {
            HStack {
                SectionHeader(title: "polypack.toml")
                Spacer()
                StatusBadge(text: app.t("project.read_only", zh: "只读", en: "Read-only"), systemImage: "lock", color: .secondary)
            }
            InlineNotice(
                text: app.t(
                    "project.edit_not_implemented",
                    zh: "当前版本仅只读展示配置内容；表单编辑与写回尚未实现，请用外部编辑器修改 polypack.toml 后重新校验。",
                    en: "This build shows the config read-only; form editing and write-back are not implemented yet. Edit polypack.toml in an external editor, then validate again."
                ),
                tone: .info
            )
            CodeBlock(text: project.configText, copyable: true)
        }
    }
}
