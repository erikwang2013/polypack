import SwiftUI

struct TargetsView: View {
    @EnvironmentObject private var app: AppModel
    @State private var filters = TargetFilters()
    @State private var selectedId: String?

    private var allTargets: [BrowserTarget] {
        TargetQueries.browserTargets(
            catalog: app.catalog,
            doctor: app.doctor,
            configPluginIds: app.project?.pluginIds ?? []
        )
    }

    private var filteredTargets: [BrowserTarget] {
        let token = Platform.catalogHostToken()
        return allTargets.filter { item in
            TargetQueries.matchesFilters(
                item.target,
                filters: filters,
                readiness: item.readiness,
                isPlugin: item.plugin,
                hostToken: token
            )
        }
    }

    private var selectedTarget: BrowserTarget? {
        guard let id = selectedId else { return nil }
        return allTargets.first { $0.target.id == id }
    }

    private var countText: String {
        app.t(
            "targets.count",
            zh: "显示 \(filteredTargets.count) / \(allTargets.count) 个目标",
            en: "Showing \(filteredTargets.count) of \(allTargets.count) targets"
        )
    }

    var body: some View {
        PageScaffold(title: app.t("targets.title"), subtitle: countText) {
            filtersCard
            if let error = app.catalogError {
                ErrorCard(problem: error, onRetry: { app.loadTargetsCatalog() })
            }
            if app.catalogLoading && allTargets.isEmpty {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(app.t("common.loading")).font(.callout).foregroundStyle(.secondary)
                }
            } else if allTargets.isEmpty {
                InlineNotice(text: app.t("targets.empty", zh: "没有可显示的目标。请检查 CLI 是否可用，或点击刷新。", en: "No targets to show. Check the CLI and refresh."), tone: .warning)
            } else {
                HStack(alignment: .top, spacing: 12) {
                    listCard
                    detailCard
                }
            }
        }
    }

    // MARK: - Filters

    private var filtersCard: some View {
        Card {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField(app.t("targets.search", zh: "搜索目标、格式、宿主、校验器…", en: "Search targets, formats, hosts, verifiers…"), text: $filters.search)
                    .textFieldStyle(.roundedBorder)
                Button(app.t("common.refresh")) {
                    app.loadTargetsCatalog()
                }
                .disabled(app.catalogLoading)
            }
            HStack(spacing: 12) {
                Picker(app.t("targets.tier"), selection: Binding(
                    get: { filters.tier ?? -1 },
                    set: { filters.tier = $0 < 0 ? nil : $0 }
                )) {
                    Text(app.t("targets.tier_all")).tag(-1)
                    Text("Tier 0").tag(0)
                    Text("Tier 1").tag(1)
                    Text("Tier 2").tag(2)
                }
                .frame(maxWidth: 190)
                Picker(app.t("targets.readiness", zh: "就绪筛选", en: "Readiness"), selection: Binding(
                    get: {
                        switch filters.readiness {
                        case .any: return 0
                        case .ready: return 1
                        case .notReady: return 2
                        }
                    },
                    set: { value in
                        filters.readiness = value == 1 ? .ready : (value == 2 ? .notReady : .any)
                    }
                )) {
                    Text(app.t("targets.readiness_any", zh: "全部状态", en: "Any readiness")).tag(0)
                    Text(app.t("targets.ready")).tag(1)
                    Text(app.t("targets.not_ready")).tag(2)
                }
                .frame(maxWidth: 190)
            }
            HStack(spacing: 14) {
                Toggle(app.t("targets.host_compatible", zh: "仅当前宿主可用", en: "Host-compatible only"), isOn: $filters.hostCompatibleOnly)
                Toggle(app.t("targets.has_verify", zh: "有校验器", en: "Has verifiers"), isOn: $filters.hasVerify)
                Toggle(app.t("targets.has_publish", zh: "有发布渠道", en: "Has publish channels"), isOn: $filters.hasPublish)
            }
            HStack(spacing: 14) {
                Toggle(app.t("state.experimental"), isOn: $filters.experimentalOnly)
                Toggle(app.t("targets.plugin_only", zh: "仅插件目标", en: "Plugin targets only"), isOn: $filters.pluginOnly)
                Spacer()
            }
        }
    }

    // MARK: - List

    private var listCard: some View {
        Card(padding: 8) {
            if filteredTargets.isEmpty {
                Text(app.t("targets.no_match", zh: "没有符合筛选条件的目标。", en: "No targets match the filters."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .padding(8)
            } else {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(filteredTargets.indices, id: \.self) { index in
                        targetRow(filteredTargets[index])
                    }
                }
            }
        }
        .frame(width: 280, alignment: .topLeading)
    }

    private func targetRow(_ item: BrowserTarget) -> some View {
        let isSelected = selectedId == item.target.id
        return Button {
            selectedId = item.target.id
        } label: {
            HStack(spacing: 6) {
                Image(systemName: readinessIcon(item.readiness))
                    .foregroundStyle(readinessColor(item.readiness))
                VStack(alignment: .leading, spacing: 1) {
                    Text(Platform.targetLabel(item.target.id))
                        .font(.callout.weight(.medium))
                        .lineLimit(1)
                    HStack(spacing: 4) {
                        Text(item.target.id)
                            .font(.system(.caption2, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                        if item.target.tier > 0 {
                            Text("T\(item.target.tier)")
                                .font(.system(.caption2, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }
                        if item.plugin {
                            Image(systemName: "puzzlepiece.extension")
                                .font(.caption2)
                                .foregroundStyle(Brand.rust)
                        }
                        if item.target.experimental {
                            Image(systemName: "flask")
                                .font(.caption2)
                                .foregroundStyle(Brand.amber)
                        }
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(isSelected ? Brand.cyan.opacity(0.14) : Color.clear, in: RoundedRectangle(cornerRadius: 6))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func readinessIcon(_ readiness: TargetReadiness) -> String {
        switch readiness {
        case .ready: return "checkmark.circle.fill"
        case .notReady: return "exclamationmark.triangle.fill"
        case .unknown: return "questionmark.circle"
        }
    }

    private func readinessColor(_ readiness: TargetReadiness) -> Color {
        switch readiness {
        case .ready: return Brand.green
        case .notReady: return Brand.amber
        case .unknown: return .secondary
        }
    }

    // MARK: - Detail

    @ViewBuilder
    private var detailCard: some View {
        Card {
            if let item = selectedTarget {
                targetDetail(item)
            } else {
                Text(app.t("targets.select_hint"))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    @ViewBuilder
    private func targetDetail(_ item: BrowserTarget) -> some View {
        let target = item.target
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(Platform.targetLabel(target.id)).font(.title3.bold())
            Text(target.id).font(.system(.callout, design: .monospaced)).foregroundStyle(.secondary)
            Spacer()
            Button(app.t("targets.copy_json", zh: "复制 JSON", en: "Copy JSON")) {
                app.copyToPasteboard(TargetQueries.copiedTargetJson(target, isPlugin: item.plugin))
            }
            .controlSize(.small)
        }
        if let desc = Platform.targetDescription(target.id) {
            Text(app.isZh ? desc.zh : desc.en)
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        HStack(spacing: 6) {
            if !target.format.isEmpty {
                StatusBadge(text: target.format, color: Brand.cyan)
            }
            StatusBadge(text: "Tier \(target.tier)", color: .secondary)
            if item.plugin {
                StatusBadge(text: app.t("build.plugin_badge", zh: "第三方", en: "Third-party"), color: Brand.rust)
            }
            if target.experimental {
                StatusBadge(text: app.t("state.experimental"), color: Brand.amber)
            }
            StatusBadge(text: readinessText(item.readiness), systemImage: readinessIcon(item.readiness), color: readinessColor(item.readiness))
        }
        if case .notReady(let missing) = item.readiness, !missing.isEmpty {
            InlineNotice(
                text: "\(app.t("targets.missing_probes", zh: "缺少必需探测", en: "Missing required probes")): \(missing.joined(separator: ", "))",
                tone: .warning
            )
        }
        Divider()
        InfoRow(label: app.t("targets.host"), value: target.hosts.joined(separator: ", "), mono: true)
        InfoRow(label: app.t("targets.format"), value: target.supportedFormats.joined(separator: ", "), mono: true)
        InfoRow(label: app.t("targets.runtime"), value: target.runtime, mono: true)
        InfoRow(label: app.t("targets.builder"), value: target.builder ?? "")
        InfoRow(label: app.t("targets.bridge"), value: target.bridge ?? "")
        InfoRow(label: app.t("targets.ui"), value: target.ui.joined(separator: ", "))
        InfoRow(label: app.t("targets.verify"), value: target.verify.joined(separator: ", "))
        InfoRow(label: app.t("targets.publish"), value: target.publish.joined(separator: ", "))
        InfoRow(label: app.t("targets.required_probes"), value: target.requiredProbes.joined(separator: ", "))
        HStack(spacing: 8) {
            Button(app.t("targets.build_this", zh: "构建此目标", en: "Build this target")) {
                if selectTargetForBuild(target.id) {
                    app.page = .build
                } else {
                    app.showToast(app.t("targets.not_buildable", zh: "该目标当前不可构建（宿主不支持或缺少工具）。", en: "This target is not buildable here (unsupported host or missing tools)."))
                }
            }
            .disabled(!isBuildable(target.id))
            .buttonStyle(.borderedProminent)
            if let choice = app.buildChoices().first(where: { $0.id == target.id }), !choice.available, let reason = choice.reason {
                Text(unavailableReasonText(reason, lang: app.lang))
                    .font(.caption)
                    .foregroundStyle(Brand.rose)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func readinessText(_ readiness: TargetReadiness) -> String {
        switch readiness {
        case .ready: return app.t("targets.ready")
        case .notReady: return app.t("targets.not_ready")
        case .unknown: return app.t("targets.readiness_unknown", zh: "未检测", en: "Unknown")
        }
    }

    private func isBuildable(_ id: String) -> Bool {
        guard let project = app.project else { return false }
        if project.summary.isWorkspace {
            return app.workspaceChoices().contains { member in
                guard member.hasConfig else { return false }
                return TargetQueries.targetChoices(
                    declared: member.declaredTargets,
                    catalog: app.catalog,
                    doctor: app.doctor,
                    pluginIds: member.pluginIds,
                    hostOS: Platform.hostOS
                ).contains { $0.id == id && $0.available }
            }
        }
        return app.buildChoices().contains { $0.id == id && $0.available }
    }

    private func selectTargetForBuild(_ id: String) -> Bool {
        guard let project = app.project else { return false }
        if project.summary.isWorkspace && app.buildWorkspaceMember == nil {
            let member = app.workspaceChoices().first { item in
                guard item.hasConfig else { return false }
                return item.declaredTargets.contains(id) || item.pluginIds.contains(id)
            }
            if let member = member {
                app.setWorkspaceMember(member.id)
            }
        }
        guard app.buildChoices().contains(where: { $0.id == id && $0.available }) else { return false }
        app.buildAllReachable = false
        app.buildSelectedTargets.insert(id)
        return true
    }
}
