import Foundation
import SwiftUI

struct CredentialSheetRequest: Identifiable {
    let id = UUID()
    let profile: String?
    let existing: String?
    let kind: CredentialKind?
}

/// Add a new credential payload to the system keychain, or update an existing
/// one. Secrets typed here only ever go to the keychain (never settings.json).
struct CredentialSheet: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.dismiss) private var dismiss
    let request: CredentialSheetRequest

    @State private var kind: CredentialKind
    @State private var profile: String
    @State private var textValues: [String: String] = [:]
    @State private var fileData: [String: Data] = [:]
    @State private var fileTexts: [String: String] = [:]
    @State private var fileNames: [String: String] = [:]
    @State private var error: String?

    init(request: CredentialSheetRequest) {
        self.request = request
        let initialKind = request.kind ?? .androidKeystore
        _kind = State(initialValue: initialKind)
        _profile = State(initialValue: request.profile ?? initialKind.defaultProfile)
    }

    private var isEdit: Bool { request.existing != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: isEdit ? "pencil" : "key.fill").foregroundStyle(Brand.cyan)
                Text(isEdit
                     ? app.t("signing.edit_title", zh: "更新凭据", en: "Update credential")
                     : app.t("signing.add_credential"))
                    .font(.headline)
                Spacer()
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    if !isEdit {
                        FormField(app.t("signing.kind", zh: "凭据类型", en: "Credential kind")) {
                            Picker("", selection: $kind) {
                                ForEach(CredentialKind.allCases, id: \.rawValue) { item in
                                    Text(item.label(app.lang)).tag(item)
                                }
                            }
                            .labelsHidden()
                            .frame(maxWidth: 420, alignment: .leading)
                        }
                        .onChange(of: kind) { next in
                            if profile.isEmpty || CredentialKind.allCases.contains(where: { $0.defaultProfile == profile }) {
                                profile = next.defaultProfile
                            }
                            clearInputs()
                        }
                    }
                    FormField(app.t("signing.profile_name", zh: "档案名称（钥匙串账户名）", en: "Profile name (keychain account)")) {
                        TextField("", text: $profile)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(.callout, design: .monospaced))
                            .frame(maxWidth: 360)
                            .disabled(isEdit)
                    }
                    if isEdit {
                        InlineNotice(
                            text: app.t("signing.edit_blank_hint", zh: "留空的字段保持原值；只有填写或重新选择文件的字段会被更新。", en: "Blank fields keep their current values; only filled or re-picked fields are updated."),
                            tone: .info
                        )
                    }
                    ForEach(kind.fields, id: \.key) { spec in
                        fieldView(spec)
                    }
                    if let error = error {
                        Text(error)
                            .font(.callout)
                            .foregroundStyle(Brand.rose)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Text(app.t("settings.secrets_in_keychain"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Divider()
            HStack(spacing: 10) {
                Spacer()
                Button(app.t("common.cancel")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(app.t("signing.save_to_keychain", zh: "保存到系统钥匙串", en: "Save to keychain")) {
                    save()
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
        }
        .frame(width: 600, height: 560)
    }

    @ViewBuilder
    private func fieldView(_ spec: FieldSpec) -> some View {
        FormField(spec.label(app.lang) + (spec.required ? " *" : "")) {
            switch spec.source {
            case .text:
                TextField("", text: Binding(
                    get: { textValues[spec.key] ?? "" },
                    set: { textValues[spec.key] = $0 }
                ))
                .textFieldStyle(.roundedBorder)
                .frame(maxWidth: 420)
            case .secret:
                SecureField("", text: Binding(
                    get: { textValues[spec.key] ?? "" },
                    set: { textValues[spec.key] = $0 }
                ))
                .textFieldStyle(.roundedBorder)
                .frame(maxWidth: 420)
            case .fileBase64:
                filePicker(spec, binary: true)
            case .fileText:
                filePicker(spec, binary: false)
            }
        }
    }

    @ViewBuilder
    private func filePicker(_ spec: FieldSpec, binary: Bool) -> some View {
        HStack(spacing: 8) {
            Button(app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                pickFile(spec, binary: binary)
            }
            Text(fileNames[spec.key] ?? app.t("signing.no_file", zh: "未选择文件", en: "No file selected"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: 0)
        }
    }

    private func pickFile(_ spec: FieldSpec, binary: Bool) {
        guard let url = FileDialogs.chooseFile(title: spec.label(app.lang)) else { return }
        do {
            if binary {
                fileData[spec.key] = try Data(contentsOf: url)
            } else {
                fileTexts[spec.key] = try String(contentsOf: url, encoding: .utf8)
            }
            fileNames[spec.key] = url.lastPathComponent
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func clearInputs() {
        textValues = [:]
        fileData = [:]
        fileTexts = [:]
        fileNames = [:]
        error = nil
    }

    private func save() {
        error = nil
        do {
            let normalized = try CredentialPayload.normalizeProfileName(profile)
            var values: [String: FieldValue] = [:]
            for spec in kind.fields {
                switch spec.source {
                case .text, .secret:
                    if let raw = textValues[spec.key], !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        values[spec.key] = .text(raw)
                    }
                case .fileBase64:
                    if let data = fileData[spec.key], !data.isEmpty {
                        values[spec.key] = .fileBytes(data)
                    }
                case .fileText:
                    if let text = fileTexts[spec.key], !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        values[spec.key] = .fileText(text)
                    }
                }
            }
            let payload: String
            if let existing = request.existing {
                payload = try CredentialPayload.updatePayload(profile: normalized, existing: existing, changes: values)
            } else {
                payload = try CredentialPayload.buildPayload(kind: kind, values: values)
            }
            try app.keychain.set(account: normalized, value: payload)
            app.updateSettings { settings in
                if !settings.credentialProfiles.contains(normalized) {
                    settings.credentialProfiles.append(normalized)
                }
                if settings.credentialProfiles.count > Settings.credentialProfilesLimit {
                    settings.credentialProfiles = Array(settings.credentialProfiles.suffix(Settings.credentialProfilesLimit))
                }
            }
            switch CredentialProfiles.testRead(backend: app.keychain, profile: normalized) {
            case .success(let resolved):
                app.showToast("\(normalized): \(CredentialProfiles.testReadOkText(app.lang)) · \(resolved.label(app.lang))")
            case .failure(let failure):
                app.showToast("\(normalized): \(failure.text(app.lang))")
            }
            dismiss()
        } catch let failure as PayloadError {
            error = failure.text(lang: app.lang)
        } catch let failure as KeychainError {
            error = Keychain.errorText(failure, lang: app.lang)
        } catch let failure as ServiceError {
            error = failure.text(lang: app.lang)
        } catch {
            self.error = error.localizedDescription
        }
    }
}
