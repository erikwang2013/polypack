import Foundation
import SwiftUI

struct SigningView: View {
    @EnvironmentObject private var app: AppModel
    @State private var credentialRequest: CredentialSheetRequest?
    @State private var pendingDelete: String?
    @State private var vaultAddr = ""
    @State private var vaultCacert = ""
    @State private var vaultToken = ""
    @State private var vaultError: String?

    private var rows: [ProfileRow] { app.credentialRows() }

    private var keyringStatus: ProfileStatus {
        switch app.keychain.probe() {
        case .available: return .available
        case .unavailable(let reason): return .unreadable(reason)
        }
    }

    private var envState: EnvState { app.currentEnvState() }

    private var targetEntries: [(target: String, profile: String?)] {
        if let project = app.project, !project.summary.isWorkspace, !project.summary.declaredTargets.isEmpty {
            let declared = project.summary.declaredTargets
            let filtered = CredentialCatalog.targetSigning.filter { declared.contains($0.target) }
            if !filtered.isEmpty { return filtered }
        }
        return CredentialCatalog.targetSigning
    }

    var body: some View {
        PageScaffold(title: app.t("signing.title")) {
            if case .unavailable(let reason) = app.keychain.probe() {
                InlineNotice(
                    text: Keychain.errorText(.unavailable(reason), lang: app.lang),
                    systemImage: "lock.trianglebadge.exclamationmark",
                    tone: .warning
                )
            }
            credentialsCard
            targetsCard
            vaultCard
        }
        .sheet(item: $credentialRequest) { request in
            CredentialSheet(request: request).environmentObject(app)
        }
        .confirmationDialog(
            app.t("signing.confirm_delete", zh: "从系统钥匙串删除该凭据？此操作不可撤销。", en: "Delete this credential from the system keychain? This cannot be undone."),
            isPresented: Binding(
                get: { pendingDelete != nil },
                set: { if !$0 { pendingDelete = nil } }
            ),
            titleVisibility: .visible
        ) {
            Button(app.t("common.delete", zh: "删除", en: "Delete"), role: .destructive) {
                if let name = pendingDelete { deleteProfile(name) }
                pendingDelete = nil
            }
            Button(app.t("common.cancel"), role: .cancel) { pendingDelete = nil }
        }
        .onAppear(perform: syncVault)
        .onChange(of: app.settings.envOverrides) { next in
            vaultAddr = next[EnvState.vaultAddrKey] ?? ""
            vaultCacert = next[EnvState.vaultCacertKey] ?? ""
        }
    }

    // MARK: - Profiles

    private var credentialsCard: some View {
        Card {
            HStack(alignment: .top) {
                SectionHeader(title: app.t("signing.profile_list"), subtitle: app.t("signing.value_hidden"))
                Spacer()
                Button(app.t("signing.add_credential")) {
                    credentialRequest = CredentialSheetRequest(profile: nil, existing: nil, kind: nil)
                }
                .buttonStyle(.borderedProminent)
            }
            if rows.isEmpty {
                Text(app.t("signing.no_profiles", zh: "暂无凭据档案。", en: "No credential profiles yet."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    ForEach(rows.indices, id: \.self) { index in
                        profileRow(rows[index])
                        if index != rows.count - 1 { Divider() }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func profileRow(_ row: ProfileRow) -> some View {
        let status = CredentialProfiles.rowStatus(row: row, keyring: keyringStatus, env: envState)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(row.name)
                    .font(.system(.callout, weight: .semibold, design: .monospaced))
                    .textSelection(.enabled)
                if row.builtin {
                    StatusBadge(text: app.t("signing.builtin", zh: "内置", en: "Built-in"), color: .secondary)
                }
                if row.saved {
                    StatusBadge(text: app.t("signing.saved", zh: "已保存", en: "Saved"), color: Brand.cyan)
                }
                if row.guidanceOnly {
                    StatusBadge(text: app.t("signing.guidance_only", zh: "仅指引", en: "Guidance only"), color: Brand.amber)
                }
                Spacer()
                StatusBadge(
                    text: status.label(app.lang),
                    systemImage: credentialStatusIcon(status),
                    color: credentialStatusColor(status)
                )
            }
            if let reason = status.reason, !reason.isEmpty {
                Text(reason)
                    .font(.caption)
                    .foregroundStyle(Brand.rose)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if !row.affectedTargets.isEmpty {
                InfoRow(
                    label: app.t("signing.affected_targets", zh: "涉及的构建目标", en: "Build targets"),
                    value: row.affectedTargets.map { Platform.targetLabel($0) }.joined(separator: ", ")
                )
            }
            let refs = row.referenceLabels(app.lang)
            if !refs.isEmpty {
                InfoRow(label: app.t("signing.credential_ref"), value: refs.joined(separator: ", "))
            }
            if let env = row.publishEnv {
                InfoRow(label: app.t("signing.publish_env", zh: "发布时注入的环境变量", en: "Injected env var for publishing"), value: env, mono: true)
            }
            if row.buildRequiresKeychain(keyringStatus) {
                InlineNotice(text: app.t("signing.build_requires_keychain"), tone: .warning)
            }
            if row.guidanceOnly {
                appleGuidanceBlock
            } else if row.keyringActions {
                actionRow(row)
            }
        }
    }

    private var appleGuidanceBlock: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(app.t(
                "signing.apple_guidance",
                zh: "Apple 公证凭据由 notarytool 自行保存在你的钥匙串中，PolyPack 不读取、不显示、也不修改它。请在终端手动执行：",
                en: "Apple notarization credentials live in your keychain under notarytool's own item; PolyPack never reads, shows, or changes it. Run this in Terminal yourself:"
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
            CodeBlock(text: CredentialCatalog.notaryCommand)
            Text(app.t(
                "signing.apple_guidance_note",
                zh: "把尖括号占位符替换为你的 Apple ID、Team ID 与应用专用密码（不要把密码发给本应用）。",
                en: "Replace the angle-bracket placeholders with your Apple ID, Team ID, and app-specific password (never paste the password into this app)."
            ))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func actionRow(_ row: ProfileRow) -> some View {
        HStack(spacing: 8) {
            Button(app.t("signing.test_read")) { testRead(row.name) }
            Button(app.t("signing.inspect_keyring", zh: "检查钥匙串", en: "Inspect keychain")) { inspect(row.name) }
            if row.publishEnv != nil {
                Button(app.t("signing.copy_env_names")) { copyEnvNames(row) }
            } else if row.saved || row.defaultKind != nil {
                Button(app.t("signing.copy_profile_name", zh: "复制档案名", en: "Copy profile name")) {
                    app.copyToPasteboard(row.name)
                }
            }
            Button(app.t("signing.edit", zh: "更新…", en: "Update…")) { beginEdit(row) }
            if row.saved {
                Button(app.t("common.delete", zh: "删除", en: "Delete"), role: .destructive) {
                    pendingDelete = row.name
                }
            }
            Spacer(minLength: 0)
        }
        .controlSize(.small)
    }

    private func credentialStatusIcon(_ status: ProfileStatus) -> String {
        switch status {
        case .available: return "checkmark.circle.fill"
        case .unconfigured: return "circle.dashed"
        case .unreadable: return "exclamationmark.triangle.fill"
        }
    }

    private func credentialStatusColor(_ status: ProfileStatus) -> Color {
        switch status {
        case .available: return Brand.green
        case .unconfigured: return .secondary
        case .unreadable: return Brand.rose
        }
    }

    // MARK: - Target signing map

    private var targetsCard: some View {
        Card {
            SectionHeader(
                title: app.t("signing.target_matrix", zh: "目标签名映射", en: "Target signing map"),
                subtitle: app.t("signing.target_matrix_hint", zh: "只读：来自 CLI 内置映射，凭据来源由工程配置决定。", en: "Read-only, from the CLI built-in map; the credential source comes from project config.")
            )
            let entries = targetEntries
            LazyVGrid(columns: [GridItem(.flexible(), alignment: .leading), GridItem(.flexible(), alignment: .leading)], spacing: 4) {
                ForEach(entries.indices, id: \.self) { index in
                    let entry = entries[index]
                    HStack(spacing: 6) {
                        Text(Platform.targetLabel(entry.target)).font(.caption)
                        Text(entry.target).font(.system(.caption2, design: .monospaced)).foregroundStyle(.secondary)
                        Spacer(minLength: 4)
                        Text(entry.profile ?? "—")
                            .font(.system(.caption2, design: .monospaced))
                            .foregroundStyle(entry.profile == nil ? .secondary : Brand.cyan)
                    }
                }
            }
        }
    }

    // MARK: - Vault

    private var vaultCard: some View {
        Card {
            SectionHeader(
                title: "Vault",
                subtitle: app.t("signing.vault_hint", zh: "供 trust_root 与 CI 使用；地址写入设置，令牌只存系统钥匙串。", en: "Used by trust_root and CI; the address goes to settings, the token only to the system keychain.")
            )
            HStack(spacing: 6) {
                StatusBadge(
                    text: envState.vaultConfigured
                        ? app.t("signing.vault_ready", zh: "Vault 已配置", en: "Vault configured")
                        : app.t("signing.vault_not_ready", zh: "Vault 未配置", en: "Vault not configured"),
                    systemImage: envState.vaultConfigured ? "checkmark.circle.fill" : "circle.dashed",
                    color: envState.vaultConfigured ? Brand.green : .secondary
                )
                StatusBadge(
                    text: envState.vaultToken
                        ? app.t("signing.vault_token_present", zh: "令牌已保存", en: "Token stored")
                        : app.t("signing.vault_token_missing", zh: "令牌缺失", en: "Token missing"),
                    color: envState.vaultToken ? Brand.cyan : .secondary
                )
            }
            FormField("VAULT_ADDR") {
                TextField("https://vault.example:8200", text: $vaultAddr)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(.callout, design: .monospaced))
                    .frame(maxWidth: 420)
            }
            FormField("VAULT_CACERT") {
                HStack(spacing: 8) {
                    TextField("/path/to/ca.pem", text: $vaultCacert)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                        .frame(maxWidth: 420)
                    Button(app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                        if let url = FileDialogs.chooseFile(title: "VAULT_CACERT") { vaultCacert = url.path }
                    }
                    .controlSize(.small)
                }
            }
            Button(app.t("common.save")) { saveVaultEnv() }
                .controlSize(.small)
            Divider()
            FormField("VAULT_TOKEN") {
                HStack(spacing: 8) {
                    SecureField("", text: $vaultToken)
                        .textFieldStyle(.roundedBorder)
                        .frame(maxWidth: 320)
                    Button(app.t("common.save")) { saveVaultToken() }
                        .controlSize(.small)
                    if envState.vaultToken {
                        Button(app.t("common.delete", zh: "删除", en: "Delete"), role: .destructive) { deleteVaultToken() }
                            .controlSize(.small)
                    }
                }
            }
            Text(app.t("signing.value_hidden"))
                .font(.caption)
                .foregroundStyle(.secondary)
            if let error = vaultError {
                Text(error)
                    .font(.caption)
                    .foregroundStyle(Brand.rose)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    // MARK: - Actions

    private func syncVault() {
        vaultAddr = app.settings.envOverrides[EnvState.vaultAddrKey] ?? ""
        vaultCacert = app.settings.envOverrides[EnvState.vaultCacertKey] ?? ""
    }

    private func testRead(_ name: String) {
        switch CredentialProfiles.testRead(backend: app.keychain, profile: name) {
        case .success(let kind):
            app.showToast("\(name): \(CredentialProfiles.testReadOkText(app.lang)) · \(kind.label(app.lang))")
        case .failure(let failure):
            app.showToast("\(name): \(failure.text(app.lang))")
        }
    }

    private func inspect(_ name: String) {
        let status = CredentialProfiles.inspectKeyring(backend: app.keychain, profile: name, lang: app.lang)
        if let reason = status.reason, !reason.isEmpty {
            app.showToast("\(name): \(status.label(app.lang)) — \(reason)")
        } else {
            app.showToast("\(name): \(status.label(app.lang))")
        }
    }

    private func copyEnvNames(_ row: ProfileRow) {
        if let env = row.publishEnv {
            app.copyToPasteboard(env)
        } else {
            app.copyToPasteboard(row.name)
        }
    }

    private func beginEdit(_ row: ProfileRow) {
        do {
            let payload = try app.keychain.get(account: row.name)
            let kind = row.defaultKind ?? (try? CredentialPayload.payloadKind(profile: row.name, payload: payload))
            guard let kind = kind else {
                app.showToast(app.t("signing.kind_unknown", zh: "无法判断该档案的凭据类型。", en: "Cannot determine this profile's credential kind."))
                return
            }
            credentialRequest = CredentialSheetRequest(profile: row.name, existing: payload, kind: kind)
        } catch let error as KeychainError {
            app.showToast(Keychain.errorText(error, lang: app.lang))
        } catch {
            app.showToast(error.localizedDescription)
        }
    }

    private func deleteProfile(_ name: String) {
        do {
            try app.keychain.delete(account: name)
        } catch let error as KeychainError {
            app.showToast(Keychain.errorText(error, lang: app.lang))
            return
        } catch {
            app.showToast(error.localizedDescription)
            return
        }
        app.updateSettings { $0.credentialProfiles.removeAll { $0 == name } }
        app.showToast(app.t("signing.deleted", zh: "已从系统钥匙串删除该凭据。", en: "Credential deleted from the system keychain."))
    }

    private func saveVaultEnv() {
        let addr = vaultAddr.trimmingCharacters(in: .whitespacesAndNewlines)
        let cacert = vaultCacert.trimmingCharacters(in: .whitespacesAndNewlines)
        if !addr.isEmpty, let error = ToolEnv.validate(key: EnvState.vaultAddrKey, value: addr) {
            vaultError = error.message(lang: app.lang, key: EnvState.vaultAddrKey)
            return
        }
        if !cacert.isEmpty, let error = ToolEnv.validate(key: EnvState.vaultCacertKey, value: cacert) {
            vaultError = error.message(lang: app.lang, key: EnvState.vaultCacertKey)
            return
        }
        vaultError = nil
        app.updateSettings { settings in
            if addr.isEmpty {
                settings.envOverrides.removeValue(forKey: EnvState.vaultAddrKey)
            } else {
                settings.envOverrides[EnvState.vaultAddrKey] = addr
            }
            if cacert.isEmpty {
                settings.envOverrides.removeValue(forKey: EnvState.vaultCacertKey)
            } else {
                settings.envOverrides[EnvState.vaultCacertKey] = cacert
            }
        }
        app.showToast(app.t("settings.saved"))
    }

    private func saveVaultToken() {
        let token = vaultToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !token.isEmpty else {
            vaultError = app.t("signing.vault_token_empty", zh: "请输入 Vault Token。", en: "Enter a Vault token.")
            return
        }
        if token.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) {
            vaultError = app.t("signing.vault_token_invalid", zh: "Vault Token 不能包含控制字符。", en: "Vault token must not contain control characters.")
            return
        }
        do {
            try app.keychain.set(account: Keychain.vaultTokenAccount, value: token)
            vaultToken = ""
            vaultError = nil
            app.showToast(app.t("signing.vault_token_saved", zh: "Vault Token 已保存到系统钥匙串。", en: "Vault token saved to the system keychain."))
        } catch let error as KeychainError {
            vaultError = Keychain.errorText(error, lang: app.lang)
        } catch {
            vaultError = error.localizedDescription
        }
    }

    private func deleteVaultToken() {
        do {
            try app.keychain.delete(account: Keychain.vaultTokenAccount)
            vaultError = nil
            app.showToast(app.t("signing.vault_token_deleted", zh: "Vault Token 已从系统钥匙串删除。", en: "Vault token deleted from the system keychain."))
        } catch let error as KeychainError {
            vaultError = Keychain.errorText(error, lang: app.lang)
        } catch {
            vaultError = error.localizedDescription
        }
    }
}
