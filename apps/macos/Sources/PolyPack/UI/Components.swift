import SwiftUI
import AppKit

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255.0,
            green: Double((hex >> 8) & 0xFF) / 255.0,
            blue: Double(hex & 0xFF) / 255.0
        )
    }
}

enum Brand {
    static let cyan = Color(hex: 0x0891B2)
    static let green = Color(hex: 0x059669)
    static let amber = Color(hex: 0xF59E0B)
    static let rose = Color(hex: 0xE11D48)
    static let rust = Color(hex: 0xEA580C)
}

struct Card<Content: View>: View {
    private let padding: CGFloat
    private let content: () -> Content

    init(padding: CGFloat = 14, @ViewBuilder content: @escaping () -> Content) {
        self.padding = padding
        self.content = content
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            content()
        }
        .padding(padding)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(nsColor: .controlBackgroundColor), in: RoundedRectangle(cornerRadius: 10))
        .overlay(
            RoundedRectangle(cornerRadius: 10)
                .stroke(Color(nsColor: .separatorColor).opacity(0.55), lineWidth: 1)
        )
    }
}

struct SectionHeader: View {
    let title: String
    var subtitle: String? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.headline)
            if let subtitle = subtitle, !subtitle.isEmpty {
                Text(subtitle).font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

struct StatusBadge: View {
    let text: String
    var systemImage: String? = nil
    var color: Color = .secondary

    var body: some View {
        HStack(spacing: 4) {
            if let systemImage = systemImage {
                Image(systemName: systemImage).imageScale(.small)
            }
            Text(text).font(.caption.weight(.medium)).lineLimit(1)
        }
        .foregroundStyle(color)
        .padding(.horizontal, 8)
        .padding(.vertical, 3)
        .background(color.opacity(0.14), in: Capsule())
    }
}

enum NoticeTone {
    case info, warning, danger, success

    var color: Color {
        switch self {
        case .info: return Brand.cyan
        case .warning: return Brand.amber
        case .danger: return Brand.rose
        case .success: return Brand.green
        }
    }

    var defaultIcon: String {
        switch self {
        case .info: return "info.circle"
        case .warning: return "exclamationmark.triangle"
        case .danger: return "xmark.octagon"
        case .success: return "checkmark.circle"
        }
    }
}

struct InlineNotice: View {
    let text: String
    var systemImage: String? = nil
    var tone: NoticeTone = .info

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: systemImage ?? tone.defaultIcon)
                .foregroundStyle(tone.color)
                .padding(.top, 1)
            Text(text)
                .font(.callout)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
            Spacer(minLength: 0)
        }
        .padding(10)
        .background(tone.color.opacity(0.08), in: RoundedRectangle(cornerRadius: 8))
    }
}

struct EmptyState: View {
    let systemImage: String
    let title: String
    var message: String? = nil
    var actionTitle: String? = nil
    var action: (() -> Void)? = nil
    var secondaryTitle: String? = nil
    var secondaryAction: (() -> Void)? = nil

    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: systemImage)
                .font(.system(size: 34))
                .foregroundStyle(.secondary)
            Text(title).font(.headline).multilineTextAlignment(.center)
            if let message = message, !message.isEmpty {
                Text(message)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                if let actionTitle = actionTitle, let action = action {
                    Button(actionTitle) { action() }.buttonStyle(.borderedProminent)
                }
                if let secondaryTitle = secondaryTitle, let secondaryAction = secondaryAction {
                    Button(secondaryTitle) { secondaryAction() }
                }
            }
        }
        .padding(28)
        .frame(maxWidth: .infinity)
    }
}

/// Diagnostic card: localized title/action from `error-codes.json`; raw CLI
/// text stays inside the collapsible technical details.
struct ErrorCard: View {
    @EnvironmentObject private var app: AppModel
    let problem: Problem
    var onRetry: (() -> Void)? = nil
    var onOpenConfig: (() -> Void)? = nil
    @State private var showDetails = false

    private var details: String { app.problemDetails(problem) }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Brand.rose)
                Text(app.problemTitle(problem))
                    .font(.headline)
                    .fixedSize(horizontal: false, vertical: true)
                if let code = problem.code, !code.isEmpty {
                    Text(code)
                        .font(.system(.caption, design: .monospaced))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Brand.rose.opacity(0.12), in: Capsule())
                        .textSelection(.enabled)
                }
                Spacer(minLength: 0)
            }
            if let action = app.problemAction(problem), !action.isEmpty {
                Text(action).font(.callout).fixedSize(horizontal: false, vertical: true)
            }
            if !details.isEmpty {
                DisclosureGroup(isExpanded: $showDetails) {
                    ScrollView {
                        Text(details)
                            .font(.system(.caption, design: .monospaced))
                            .textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: 160)
                    .padding(8)
                    .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 6))
                } label: {
                    Text(app.t("error.technical_details")).font(.caption)
                }
            }
            HStack(spacing: 8) {
                if let onRetry = onRetry {
                    Button(app.t("error.retry")) { onRetry() }
                }
                if let onOpenConfig = onOpenConfig {
                    Button(app.t("error.open_project_config")) { onOpenConfig() }
                }
                Button(app.t("error.copy_diagnostic")) {
                    app.copyToPasteboard(details.isEmpty ? app.problemTitle(problem) : details)
                }
                Button(app.t("common.open_docs")) { app.openURL(Docs.repoURL) }
            }
            .controlSize(.small)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Brand.rose.opacity(0.06), in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Brand.rose.opacity(0.35), lineWidth: 1))
    }
}

struct CodeBlock: View {
    @EnvironmentObject private var app: AppModel
    let text: String
    var copyable = true

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Text(text.isEmpty ? "—" : text)
                .font(.system(.caption, design: .monospaced))
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            if copyable && !text.isEmpty {
                Button {
                    app.copyToPasteboard(text)
                } label: {
                    Image(systemName: "doc.on.doc")
                }
                .buttonStyle(.borderless)
                .help(app.t("common.copy_command"))
            }
        }
        .padding(8)
        .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color(nsColor: .separatorColor).opacity(0.5), lineWidth: 1))
    }
}

struct InfoRow: View {
    let label: String
    let value: String
    var mono = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(label)
                .font(.callout)
                .foregroundStyle(.secondary)
                .frame(width: 150, alignment: .leading)
            Text(value.isEmpty ? "—" : value)
                .font(mono ? .system(.callout, design: .monospaced) : .callout)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
    }
}

struct FormField<Content: View>: View {
    let label: String
    var hint: String? = nil
    private let content: () -> Content

    init(_ label: String, hint: String? = nil, @ViewBuilder content: @escaping () -> Content) {
        self.label = label
        self.hint = hint
        self.content = content
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.caption.weight(.medium)).foregroundStyle(.secondary)
            content()
            if let hint = hint, !hint.isEmpty {
                Text(hint).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
