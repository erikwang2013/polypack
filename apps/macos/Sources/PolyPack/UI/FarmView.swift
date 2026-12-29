import SwiftUI

struct FarmView: View {
    @EnvironmentObject private var app: AppModel

    @State private var workerDir = ""
    @State private var workerId = ""
    @State private var workerTargets = ""
    @State private var workerJobs = ""
    @State private var workerIdle = ""
    @State private var workerCache = ""
    @State private var workerWorkDir = ""
    @State private var workerCredentials = ""

    @State private var submitConfig = ""
    @State private var submitDir = ""
    @State private var submitTargets = ""
    @State private var submitProfile = "local"
    @State private var submitWait = ""
    @State private var submitRetries = ""
    @State private var submitProjectDir = ""
    @State private var submitCache = ""
    @State private var errorText: String?

    private var declaredTargets: [String] { app.project?.summary.declaredTargets ?? [] }

    var body: some View {
        PageScaffold(title: app.t("farm.title")) {
            InlineNotice(
                text: app.t(
                    "farm.local_note",
                    zh: "农场 worker 与 submit 在本机以 sidecar 子进程运行，共用单一任务通道：worker 运行期间不能同时提交任务。远端调度与农场池状态不在客户端管理。",
                    en: "Farm worker and submit run locally as sidecar child processes on the single task channel: submit cannot run while a worker is active. Remote scheduling and farm pool state are not managed by the client."
                ),
                tone: .info
            )
            workerCard
            submitCard
            RunnerPanel()
        }
        .onAppear {
            if submitConfig.isEmpty { submitConfig = FarmArgs.defaultConfig }
        }
    }

    // MARK: - Worker

    private var workerCard: some View {
        Card {
            HStack(spacing: 8) {
                SectionHeader(title: app.t("farm.worker"), subtitle: "polypack farm worker")
                Spacer()
                if app.farmWorkerActive {
                    ProgressView().controlSize(.small)
                    StatusBadge(text: app.t("state.running"), systemImage: "arrow.triangle.2.circlepath", color: Brand.cyan)
                }
                StatusBadge(
                    text: app.t("farm.worker_status"),
                    systemImage: app.farmWorkerActive ? "checkmark.circle.fill" : "circle.dashed",
                    color: app.farmWorkerActive ? Brand.green : .secondary
                )
            }
            if app.farmWorkerActive && !app.farmWorkerStatus.isEmpty {
                Text(app.farmWorkerStatus)
                    .font(.system(.caption, design: .monospaced))
                    .foregroundStyle(Brand.cyan)
                    .textSelection(.enabled)
            }
            HStack(alignment: .top, spacing: 16) {
                VStack(alignment: .leading, spacing: 8) {
                    FormField(app.t("farm.worker_id")) { monoField($workerId, placeholder: "worker-1") }
                    FormField(app.t("farm.dir", zh: "农场目录", en: "Farm directory")) { monoField($workerDir, placeholder: FarmArgs.defaultFarmDir) }
                    FormField(app.t("farm.targets"), hint: hintTargets) { monoField($workerTargets, placeholder: "android, linux") }
                    FormField(app.t("farm.jobs", zh: "最多任务数（0 = 不限）", en: "Max jobs (0 = unlimited)")) { monoField($workerJobs, placeholder: "0") }
                }
                VStack(alignment: .leading, spacing: 8) {
                    FormField(app.t("farm.idle", zh: "空闲退出秒数", en: "Idle seconds"), hint: "default \(FarmArgs.defaultIdleSecs)") { monoField($workerIdle, placeholder: String(FarmArgs.defaultIdleSecs)) }
                    FormField(app.t("farm.cache", zh: "缓存后端", en: "Cache backend"), hint: app.t("farm.cache_hint", zh: "local、共享目录或 s3://<bucket>[/<prefix>]；留空 = local。", en: "local, a shared directory, or s3://<bucket>[/<prefix>]; blank = local.")) { monoField($workerCache, placeholder: "local") }
                    FormField(app.t("farm.work_dir", zh: "工作目录父路径（可选）", en: "Work directory parent (optional)")) { monoField($workerWorkDir) }
                    FormField(app.t("farm.credentials", zh: "凭据映射（只填名字，不填值）", en: "Credential mappings (names only)"), hint: app.t("farm.credentials_hint", zh: "逗号分隔，每项 <档案名>=env:<变量名>；明文值绝不填入。", en: "Comma-separated, each <profile>=env:<VAR>; never enter plaintext values.")) { monoField($workerCredentials, placeholder: "publish-wechat=env:POLYPACK_WECHAT_CRED") }
                }
            }
            HStack(spacing: 8) {
                if app.farmWorkerActive {
                    Button(app.t("farm.stop_worker")) { app.stopFarmWorker() }
                } else {
                    Button(app.t("farm.start_worker")) { startWorker() }
                        .buttonStyle(.borderedProminent)
                        .disabled(app.tasks.isRunning)
                }
                if app.tasks.isRunning && !app.farmWorkerActive {
                    Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
        }
    }

    // MARK: - Submit

    private var submitCard: some View {
        Card {
            SectionHeader(title: app.t("farm.submit"), subtitle: "polypack farm submit")
            HStack(alignment: .top, spacing: 16) {
                VStack(alignment: .leading, spacing: 8) {
                    FormField(app.t("farm.config", zh: "构建地配置路径", en: "Build-site config path")) { monoField($submitConfig, placeholder: FarmArgs.defaultConfig) }
                    FormField(app.t("farm.dir", zh: "农场目录", en: "Farm directory")) { monoField($submitDir, placeholder: FarmArgs.defaultFarmDir) }
                    FormField(app.t("farm.targets"), hint: hintTargets) { monoField($submitTargets, placeholder: "android, linux") }
                    FormField(app.t("farm.profile", zh: "构建 profile", en: "Build profile")) {
                        Picker("", selection: $submitProfile) {
                            Text("local").tag("local")
                            Text("ci").tag("ci")
                        }
                        .labelsHidden()
                        .frame(maxWidth: 160, alignment: .leading)
                    }
                }
                VStack(alignment: .leading, spacing: 8) {
                    FormField(app.t("farm.wait", zh: "等待上限秒数", en: "Wait limit seconds"), hint: "default \(FarmArgs.defaultWaitSecs)") { monoField($submitWait, placeholder: String(FarmArgs.defaultWaitSecs)) }
                    FormField(app.t("farm.retries", zh: "重试次数", en: "Retries"), hint: "default \(FarmArgs.defaultRetries)") { monoField($submitRetries, placeholder: String(FarmArgs.defaultRetries)) }
                    FormField(app.t("farm.project_dir", zh: "构建地工程路径（可选）", en: "Build-site project path (optional)")) { monoField($submitProjectDir) }
                    FormField(app.t("farm.cache", zh: "缓存后端", en: "Cache backend")) { monoField($submitCache, placeholder: "local") }
                }
            }
            if let error = errorText {
                Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                Button(app.t("farm.submit")) { submit() }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.farmWorkerActive || app.runner.running)
                if app.farmWorkerActive {
                    Text(app.t("farm.worker_busy", zh: "worker 运行中，先停止 worker 再提交任务。", en: "A worker is running; stop it before submitting a job."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                if app.tasks.isRunning && !app.runner.running && !app.farmWorkerActive {
                    Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
        }
    }

    private var hintTargets: String {
        if declaredTargets.isEmpty {
            return app.t("farm.targets_hint_empty", zh: "逗号分隔的目标 id；留空 = 由 CLI 决定。", en: "Comma-separated target ids; blank lets the CLI decide.")
        }
        return app.t("farm.targets_hint", zh: "逗号分隔；声明目标：\(declaredTargets.joined(separator: ", "))", en: "Comma-separated; declared targets: \(declaredTargets.joined(separator: ", "))")
    }

    // MARK: - Helpers

    private func monoField(_ text: Binding<String>, placeholder: String = "") -> some View {
        TextField(placeholder, text: text)
            .textFieldStyle(.roundedBorder)
            .font(.system(.callout, design: .monospaced))
            .frame(maxWidth: 340)
    }

    private func parseList(_ raw: String) -> [String] {
        raw.split(whereSeparator: { $0 == "," || $0 == "\n" })
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
    }

    // MARK: - Actions

    private func startWorker() {
        let input = FarmArgs.WorkerInput(
            dir: workerDir,
            id: workerId,
            targets: parseList(workerTargets),
            jobs: workerJobs,
            idleSecs: workerIdle,
            cache: workerCache,
            workDir: workerWorkDir,
            credentials: parseList(workerCredentials)
        )
        errorText = nil
        app.startFarmWorker(input)
    }

    private func submit() {
        let input = FarmArgs.SubmitInput(
            config: submitConfig,
            dir: submitDir,
            targets: parseList(submitTargets),
            profile: submitProfile,
            waitSecs: submitWait,
            retries: submitRetries,
            projectDir: submitProjectDir,
            cache: submitCache
        )
        do {
            let args = try FarmArgs.submitArgs(input)
            errorText = nil
            app.runCommand(title: "polypack farm submit", args: args, cwd: app.project?.root)
        } catch let error as ServiceError {
            errorText = error.text(lang: app.lang)
        } catch {
            errorText = error.localizedDescription
        }
    }
}
