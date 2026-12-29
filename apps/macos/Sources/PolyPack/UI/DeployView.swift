import SwiftUI

struct DeployView: View {
    @EnvironmentObject private var app: AppModel
    @State private var staticDir = ""
    @State private var configPath = ""
    @State private var errorText: String?

    private var configError: String? {
        if staticDir.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return app.t("deploy.dir_required", zh: "请选择静态目录。", en: "Choose the static directory.")
        }
        if configPath.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return app.t("deploy.config_required", zh: "请选择 LIFF 配置文件（line-liff.toml）。", en: "Choose the LIFF config file (line-liff.toml).")
        }
        return nil
    }

    var body: some View {
        PageScaffold(title: app.t("deploy.title")) {
            InlineNotice(text: app.t("deploy.dry_run_note"), systemImage: "wifi.slash", tone: .info)
            Card {
                SectionHeader(title: app.t("deploy.title"))
                Text(app.t(
                    "deploy.about",
                    zh: "校验 LINE LIFF 托管配置与 Web 构建产物目录，并在输出中给出 LINE Developers Console 的人工步骤。命令始终是本地校验：不联网、不上传。",
                    en: "Validates the LINE LIFF hosting config and web output directory, then prints manual steps for the LINE Developers Console. The command is always local: no network and no upload."
                ))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                FormField(app.t("deploy.static_dir")) {
                    HStack(spacing: 8) {
                        TextField("", text: $staticDir)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(.callout, design: .monospaced))
                            .frame(maxWidth: 420)
                        Button(app.t("common.choose_folder")) {
                            if let url = FileDialogs.chooseFolder(title: app.t("deploy.static_dir")) { staticDir = url.path }
                        }
                        .controlSize(.small)
                    }
                }
                FormField(app.t("deploy.config"), hint: app.t("deploy.config_hint", zh: "line-liff.toml（schema = 1：liff_id、endpoint、channel_id、scopes）。", en: "line-liff.toml (schema = 1: liff_id, endpoint, channel_id, scopes).")) {
                    HStack(spacing: 8) {
                        TextField("line-liff.toml", text: $configPath)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(.callout, design: .monospaced))
                            .frame(maxWidth: 420)
                        Button(app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                            if let url = FileDialogs.chooseFile(title: "line-liff.toml") { configPath = url.path }
                        }
                        .controlSize(.small)
                    }
                }
                if let error = errorText {
                    Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
                }
                HStack(spacing: 8) {
                    Button(app.t("deploy.validate")) { validate() }
                        .buttonStyle(.borderedProminent)
                        .disabled(configError != nil || app.runner.running)
                    if let hint = configError {
                        Text(hint).font(.caption).foregroundStyle(.secondary)
                    }
                    if app.tasks.isRunning && !app.runner.running {
                        Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                }
            }
            RunnerPanel()
            Card {
                SectionHeader(title: app.t("deploy.steps"))
                Text(app.t(
                    "deploy.steps_placeholder",
                    zh: "当前客户端不单独渲染图形化步骤列表；校验通过后，Console 人工步骤会出现在上方运行输出的 deploy 事件中。",
                    en: "The client does not render a separate graphical step list yet; after validation succeeds, the manual Console steps appear in the deploy event of the runner output above."
                ))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            }
        }
        .onAppear {
            if configPath.isEmpty, let project = app.project {
                configPath = project.root.appendingPathComponent("line-liff.toml").path
            }
        }
    }

    private func validate() {
        do {
            let dir = try LocalPath.required(staticDir, zh: "静态目录", en: "Static directory")
            let config = try LocalPath.required(configPath, zh: "LIFF 配置", en: "LIFF config")
            errorText = nil
            app.runCommand(
                title: "polypack deploy line-liff",
                args: CommandArgs.deployLineLiffArgs(dir: dir, config: config),
                cwd: app.project?.root
            )
        } catch let error as ServiceError {
            errorText = error.text(lang: app.lang)
        } catch {
            errorText = error.localizedDescription
        }
    }
}
