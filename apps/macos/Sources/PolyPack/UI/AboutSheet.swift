import SwiftUI

struct AboutSheet: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .center, spacing: 12) {
                ZStack {
                    RoundedRectangle(cornerRadius: 12).fill(Brand.cyan.opacity(0.16))
                    Image(systemName: "shippingbox.fill")
                        .font(.system(size: 28))
                        .foregroundStyle(Brand.cyan)
                }
                .frame(width: 56, height: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text(AppInfo.name).font(.title2.bold())
                    Text(app.t("about.tagline", zh: "跨平台本地构建与发布工作台（macOS 原生客户端）", en: "Local cross-platform build & publish workbench (native macOS client)"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
            .padding(20)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    InfoRow(label: app.t("settings.gui_version"), value: AppInfo.version)
                    InfoRow(label: app.t("settings.cli_version"), value: app.cliVersion ?? app.t("state.unknown", zh: "未知", en: "Unknown"))
                    InfoRow(label: app.t("settings.cli_path"), value: app.sidecarPath ?? "—", mono: true)
                    InfoRow(label: app.t("settings.open_config_dir"), value: app.settingsURL.deletingLastPathComponent().path, mono: true)
                    if let error = app.sidecarError {
                        ErrorCard(problem: error, onRetry: { _ = try? app.resolveSidecar() })
                    }
                    Text(app.isZh ? Docs.otaDistinctionZh : Docs.otaDistinctionEn)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    Divider()
                    Text(app.t("settings.docs_links", zh: "文档与链接", en: "Docs & links"))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(Docs.links) { link in
                            Button(link.label(lang: app.lang)) { app.openURL(link.url) }
                                .buttonStyle(.link)
                                .font(.caption)
                        }
                    }
                    HStack(spacing: 8) {
                        Button(app.t("common.copy_diagnostics")) { app.copyDiagnostics() }
                        Button(app.t("help.open_logs")) { app.openLogFolder() }
                        Button(app.t("onboarding.reset", zh: "重新运行引导", en: "Run onboarding again")) {
                            app.updateSettings { $0.onboardingDone = false }
                            dismiss()
                        }
                        Spacer()
                    }
                    .controlSize(.small)
                    Text(app.t("about.license", zh: "PolyPack 桌面客户端与共享字串来自本仓库；构建与校验真值以内置 CLI 为准。", en: "The PolyPack desktop client and shared strings come from this repository; the bundled CLI remains the source of truth for builds and verification."))
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Divider()
            HStack {
                Spacer()
                Button(app.t("common.close")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
        }
        .frame(width: 520, height: 520)
    }
}
