import SwiftUI

struct CommandPaletteView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.dismiss) private var dismiss

    private struct Item: Identifiable {
        let id: String
        let title: String
        let subtitle: String
        let icon: String
        let run: () -> Void
    }

    @State private var query = ""
    @State private var selectedIndex = 0
    @FocusState private var searchFocused: Bool

    private var items: [Item] {
        var out: [Item] = []
        for page in AppPage.allCases {
            let title = app.t(page.titleKey)
            out.append(Item(
                id: "page.\(page.rawValue)",
                title: title,
                subtitle: app.t(page.section.titleKey),
                icon: page.icon,
                run: { [app] in app.page = page }
            ))
        }
        out.append(Item(
            id: "action.new",
            title: app.t("new_project.create"),
            subtitle: app.t("header.open_project"),
            icon: "plus.square",
            run: { [app] in app.showNewProjectSheet = true }
        ))
        out.append(Item(
            id: "action.open_project",
            title: app.t("header.open_project"),
            subtitle: app.t("project.no_project_hint"),
            icon: "folder.badge.plus",
            run: { [app] in app.openProjectPanel() }
        ))
        out.append(Item(
            id: "action.open_config",
            title: app.t("header.open_config_file"),
            subtitle: app.t("common.open_config"),
            icon: "doc.badge.gearshape",
            run: { [app] in app.openConfigPanel() }
        ))
        out.append(Item(
            id: "action.build",
            title: app.buildButtonTitle,
            subtitle: app.t("build.title"),
            icon: "hammer",
            run: { [app] in
                if app.canStartBuild {
                    app.startBuild()
                } else {
                    app.page = .build
                }
            }
        ))
        out.append(Item(
            id: "action.verify",
            title: app.t("verify.run"),
            subtitle: app.t("verify.title"),
            icon: "checkmark.shield",
            run: { [app] in
                app.page = .verify
                if app.canStartVerify { app.startVerify(withSbom: false) }
            }
        ))
        out.append(Item(
            id: "action.doctor",
            title: app.t("toolbox.doctor"),
            subtitle: app.t("toolbox.title"),
            icon: "stethoscope",
            run: { [app] in
                app.page = .toolbox
                app.runDoctor()
            }
        ))
        out.append(Item(
            id: "action.logs",
            title: app.t("help.open_logs"),
            subtitle: app.t("toolbox.logs"),
            icon: "doc.text.magnifyingglass",
            run: { [app] in app.openLogFolder() }
        ))
        out.append(Item(
            id: "action.diagnostics",
            title: app.t("common.copy_diagnostics"),
            subtitle: app.t("settings.title"),
            icon: "square.and.arrow.up",
            run: { [app] in app.copyDiagnostics() }
        ))
        out.append(Item(
            id: "action.shortcuts",
            title: app.t("help.shortcuts"),
            subtitle: app.t("help.title"),
            icon: "keyboard",
            run: { [app] in app.showShortcutsSheet = true }
        ))
        out.append(Item(
            id: "action.about",
            title: app.t("nav.about"),
            subtitle: AppInfo.name,
            icon: "info.circle",
            run: { [app] in app.showAboutSheet = true }
        ))
        return out
    }

    private var filtered: [Item] {
        let needle = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !needle.isEmpty else { return items }
        return items.filter { item in
            item.title.lowercased().contains(needle)
                || item.subtitle.lowercased().contains(needle)
                || item.id.lowercased().contains(needle)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField(app.t("palette.placeholder", zh: "搜索页面或操作…", en: "Search pages or actions…"), text: $query)
                    .textFieldStyle(.plain)
                    .font(.title3)
                    .focused($searchFocused)
                    .onSubmit { runSelected() }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            Divider()
            let results = filtered
            if results.isEmpty {
                Text(app.t("palette.empty", zh: "没有匹配的页面或操作。", en: "No matching pages or actions."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        VStack(alignment: .leading, spacing: 2) {
                            ForEach(results.indices, id: \.self) { index in
                                row(results[index], isSelected: index == selectedIndex)
                                    .id(index)
                                    .onHover { hovering in
                                        if hovering { selectedIndex = index }
                                    }
                            }
                        }
                        .padding(8)
                    }
                    .onChange(of: selectedIndex) { next in
                        proxy.scrollTo(next, anchor: .center)
                    }
                }
            }
            Divider()
            HStack(spacing: 10) {
                Text(app.t("palette.hint", zh: "↑↓ 选择 · ↵ 执行 · Esc 关闭", en: "↑↓ select · ↵ run · Esc close"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Spacer()
                Button(app.t("common.close")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
        }
        .frame(width: 560, height: 460)
        .onAppear { searchFocused = true }
        .onChange(of: query) { _ in selectedIndex = 0 }
        .onMoveCommand { direction in
            let count = filtered.count
            guard count > 0 else { return }
            switch direction {
            case .up:
                selectedIndex = max(0, selectedIndex - 1)
            case .down:
                selectedIndex = min(count - 1, selectedIndex + 1)
            default:
                break
            }
        }
    }

    private func row(_ item: Item, isSelected: Bool) -> some View {
        Button {
            selectedIndex = firstIndex(of: item)
            run(item)
        } label: {
            HStack(spacing: 10) {
                Image(systemName: item.icon)
                    .foregroundStyle(isSelected ? Brand.cyan : .secondary)
                    .frame(width: 20)
                VStack(alignment: .leading, spacing: 1) {
                    Text(item.title).font(.callout.weight(.medium))
                    Text(item.subtitle).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
                if isSelected {
                    Image(systemName: "return").font(.caption2).foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(isSelected ? Brand.cyan.opacity(0.14) : Color.clear, in: RoundedRectangle(cornerRadius: 6))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func firstIndex(of item: Item) -> Int {
        filtered.firstIndex { $0.id == item.id } ?? 0
    }

    private func runSelected() {
        let results = filtered
        guard results.indices.contains(selectedIndex) else { return }
        run(results[selectedIndex])
    }

    private func run(_ item: Item) {
        dismiss()
        // Let the sheet finish dismissing before mutating navigation/sheets.
        DispatchQueue.main.async {
            item.run()
        }
    }
}
