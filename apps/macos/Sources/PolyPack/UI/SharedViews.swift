import SwiftUI

func unavailableReasonText(_ reason: UnavailableReason, lang: String) -> String {
    let zh = lang == "zh"
    switch reason {
    case .host(let hosts):
        return zh
            ? "当前宿主不支持（需要：\(hosts.joined(separator: " / "))）"
            : "Not supported on this host (requires: \(hosts.joined(separator: " / ")))"
    case .missingProbes(let missing):
        return zh
            ? "缺少工具：\(missing.joined(separator: ", "))"
            : "Missing tools: \(missing.joined(separator: ", "))"
    }
}

struct TargetChoiceRow: View {
    @EnvironmentObject private var app: AppModel
    let choice: TargetChoice
    let isOn: Bool
    let onToggle: (Bool) -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Toggle(isOn: Binding(get: { isOn }, set: { onToggle($0) })) {
                EmptyView()
            }
            .labelsHidden()
            .disabled(!choice.available)

            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(Platform.targetLabel(choice.id)).font(.callout.weight(.medium))
                    Text(choice.id).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                    if !choice.format.isEmpty {
                        StatusBadge(text: choice.format, color: Brand.cyan)
                    }
                    if choice.plugin {
                        StatusBadge(
                            text: app.t("build.plugin_badge", zh: "第三方", en: "Third-party"),
                            systemImage: "puzzlepiece.extension",
                            color: Brand.rust
                        )
                    }
                    if choice.recommended && !choice.plugin {
                        StatusBadge(text: app.t("build.recommended_short", zh: "推荐", en: "Recommended"), color: Brand.green)
                    }
                    if !choice.available {
                        StatusBadge(text: app.t("build.target_unreachable"), systemImage: "nosign", color: Brand.rose)
                    }
                }
                if !choice.available, let reason = choice.reason {
                    Text(unavailableReasonText(reason, lang: app.lang))
                        .font(.caption)
                        .foregroundStyle(Brand.rose)
                }
                if let desc = Platform.targetDescription(choice.id) {
                    Text(app.isZh ? desc.zh : desc.en)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 4)
        .opacity(choice.available ? 1 : 0.65)
    }
}

struct ProbeStatusRow: View {
    @EnvironmentObject private var app: AppModel
    let probe: ProbeItem

    private var status: Platform.ProbeStatus { Platform.probeStatus(probe) }

    private var icon: String {
        switch status {
        case .found: return "checkmark.circle.fill"
        case .missing: return "xmark.octagon.fill"
        case .optional: return "minus.circle"
        }
    }

    private var color: Color {
        switch status {
        case .found: return Brand.green
        case .missing: return Brand.rose
        case .optional: return .secondary
        }
    }

    private var description: String? {
        guard let desc = Platform.probeDescription(probe.id) else { return nil }
        return app.isZh ? desc.zh : desc.en
    }

    private var installCommand: String? {
        Platform.extractInstallCommand(probe.note ?? "")
    }

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: icon).foregroundStyle(color).padding(.top, 1)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(probe.id).font(.system(.callout, design: .monospaced))
                    if let found = probe.found, !found.version.isEmpty {
                        Text(found.version).font(.caption).foregroundStyle(.secondary)
                    }
                    if status == .optional {
                        StatusBadge(text: app.t("toolbox.probe_optional", zh: "可选", en: "Optional"), color: .secondary)
                    }
                }
                if let description = description {
                    Text(description).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                if let found = probe.found, !found.path.isEmpty {
                    Text(found.path)
                        .font(.system(.caption2, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                if status != .found, let note = probe.note, !note.isEmpty {
                    Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                if status != .found, let command = installCommand {
                    HStack(spacing: 6) {
                        Text(command)
                            .font(.system(.caption, design: .monospaced))
                            .textSelection(.enabled)
                            .lineLimit(2)
                        Button(app.t("common.copy_command")) {
                            app.copyToPasteboard(command)
                        }
                        .controlSize(.small)
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 3)
    }
}

func stageStatusText(_ status: StageStatus, app: AppModel) -> String {
    switch status {
    case .pending: return app.t("build.stage_pending", zh: "待执行", en: "Pending")
    case .running: return app.t("state.running")
    case .done: return app.t("state.succeeded")
    case .warning: return app.t("state.warning")
    case .failed: return app.t("state.failed")
    case .skipped: return app.t("state.skipped")
    case .cancelled: return app.t("state.cancelled")
    }
}

func stageStatusIcon(_ status: StageStatus) -> String {
    switch status {
    case .pending: return "circle"
    case .running: return "arrow.triangle.2.circlepath"
    case .done: return "checkmark.circle.fill"
    case .warning: return "exclamationmark.triangle.fill"
    case .failed: return "xmark.octagon.fill"
    case .skipped: return "minus.circle"
    case .cancelled: return "slash.circle"
    }
}

func stageStatusColor(_ status: StageStatus) -> Color {
    switch status {
    case .pending: return .secondary
    case .running: return Brand.cyan
    case .done: return Brand.green
    case .warning: return Brand.amber
    case .failed: return Brand.rose
    case .skipped, .cancelled: return .secondary
    }
}

func configErrorRow(_ error: ConfigError) -> some View {
    VStack(alignment: .leading, spacing: 2) {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(error.code).font(.system(.caption, design: .monospaced)).foregroundStyle(Brand.rose)
            Text(error.message).font(.caption).fixedSize(horizontal: false, vertical: true)
        }
        if let hint = error.hint, !hint.isEmpty {
            Text(hint).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}
