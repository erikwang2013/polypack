import Foundation
import SwiftUI

struct ShortcutsView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.dismiss) private var dismiss

    private struct Shortcut: Identifiable {
        let id = UUID()
        let keys: String
        let zh: String
        let en: String
    }

    private struct Group: Identifiable {
        let id = UUID()
        let titleZh: String
        let titleEn: String
        let items: [Shortcut]
    }

    private var groups: [Group] {
        [
            Group(titleZh: "项目与文件", titleEn: "Project & files", items: [
                Shortcut(keys: "⌘N", zh: "新建项目", en: "New project"),
                Shortcut(keys: "⌘O", zh: "打开工程", en: "Open project"),
                Shortcut(keys: "⌘K", zh: "命令面板", en: "Command palette"),
                Shortcut(keys: "⌘,", zh: "打开设置", en: "Open Settings"),
                Shortcut(keys: "⌘Q", zh: "退出 PolyPack", en: "Quit PolyPack")
            ]),
            Group(titleZh: "页面导航", titleEn: "Navigate pages", items: [
                Shortcut(keys: "⌘1", zh: "首页", en: "Home"),
                Shortcut(keys: "⌘2", zh: "项目", en: "Project"),
                Shortcut(keys: "⌘3", zh: "构建", en: "Build"),
                Shortcut(keys: "⌘4", zh: "校验与 SBOM", en: "Verify & SBOM"),
                Shortcut(keys: "⌘5", zh: "目标浏览器", en: "Targets"),
                Shortcut(keys: "⌘6", zh: "历史", en: "History"),
                Shortcut(keys: "⌘7", zh: "签名与凭据", en: "Signing & Credentials"),
                Shortcut(keys: "⌘8", zh: "商店提审", en: "Store Publish"),
                Shortcut(keys: "⌘9", zh: "设置", en: "Settings")
            ]),
            Group(titleZh: "构建与任务", titleEn: "Build & tasks", items: [
                Shortcut(keys: "⌘B", zh: "开始构建（不满足条件时跳到构建页）", en: "Start build (or jump to Build when blocked)"),
                Shortcut(keys: "Esc", zh: "关闭表单 / 取消弹层", en: "Close sheets / cancel dialogs")
            ])
        ]
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "keyboard").foregroundStyle(Brand.cyan)
                Text(app.t("help.shortcuts")).font(.headline)
                Spacer()
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    ForEach(groups) { group in
                        VStack(alignment: .leading, spacing: 6) {
                            Text(app.isZh ? group.titleZh : group.titleEn)
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(.secondary)
                            ForEach(group.items) { item in
                                HStack(spacing: 12) {
                                    Text(item.keys)
                                        .font(.system(.caption, design: .monospaced).weight(.semibold))
                                        .frame(width: 56, alignment: .leading)
                                        .padding(.horizontal, 6)
                                        .padding(.vertical, 3)
                                        .background(Color(nsColor: .controlBackgroundColor), in: RoundedRectangle(cornerRadius: 5))
                                        .overlay(RoundedRectangle(cornerRadius: 5).stroke(Color(nsColor: .separatorColor).opacity(0.6), lineWidth: 1))
                                    Text(app.isZh ? item.zh : item.en).font(.callout)
                                    Spacer(minLength: 0)
                                }
                            }
                        }
                    }
                    Text(app.t(
                        "help.shortcuts_note",
                        zh: "快捷键由原生菜单栏提供；在文本框中输入时 ⌘ 组合键仍可用。",
                        en: "Shortcuts come from the native menu bar; ⌘ combinations still work while typing in text fields."
                    ))
                    .font(.caption)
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
        .frame(width: 480, height: 560)
    }
}
