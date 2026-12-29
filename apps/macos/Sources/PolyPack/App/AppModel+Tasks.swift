import Foundation
import AppKit

/// Long-running sidecar tasks: build, verify and the compact-page runner.
extension AppModel {
    // MARK: - Build planning

    func orderedSelectedBuildTargets() -> [String] {
        buildChoices().filter { buildSelectedTargets.contains($0.id) && $0.available }.map { $0.id }
    }

    func currentBuildPlan() -> BuildPlan? {
        guard let project = project else { return nil }
        let profile = settings.mode == "advanced" ? buildProfile : "local"
        let config = project.configPath.path
        if project.summary.isWorkspace {
            if let member = buildWorkspaceMember {
                let all = buildAllReachable
                return BuildPlan(
                    config: config,
                    profile: profile,
                    targets: all ? [] : orderedSelectedBuildTargets(),
                    allReachable: all,
                    workspace: false,
                    app: member
                )
            }
            return BuildPlan(config: config, profile: profile, targets: [], allReachable: true, workspace: true, app: nil)
        }
        let all = buildAllReachable
        return BuildPlan(
            config: config,
            profile: profile,
            targets: all ? [] : orderedSelectedBuildTargets(),
            allReachable: all,
            workspace: false,
            app: nil
        )
    }

    func equivalentBuildCommand() -> String? {
        guard let plan = currentBuildPlan() else { return nil }
        return CommandArgs.equivalentCommand(plan)
    }

    func buildStartBlocker() -> String? {
        guard let project = project else { return t("build.no_project") }
        if project.summary.isWorkspace {
            if let member = buildWorkspaceMember {
                if buildMemberConfigMissing() {
                    return t(
                        "build.member_config_missing",
                        zh: "无法读取成员配置 polypack.toml。",
                        en: "Cannot read the member's polypack.toml."
                    )
                }
                if !buildAllReachable && orderedSelectedBuildTargets().isEmpty {
                    return t("build.no_targets_selected")
                }
                return nil
            }
            return workspaceChoices().isEmpty ? t("build.no_targets_selected") : nil
        }
        if !buildAllReachable && orderedSelectedBuildTargets().isEmpty {
            return t("build.no_targets_selected")
        }
        return nil
    }

    var canStartBuild: Bool {
        !buildRunning && !tasks.isRunning && buildStartBlocker() == nil
    }

    var buildButtonTitle: String {
        let count = buildAllReachable ? orderedSelectedBuildTargets().count : orderedSelectedBuildTargets().count
        return Localizer.fill(t("build.start_button"), count: count)
    }

    // MARK: - Build run

    func startBuild() {
        guard !buildRunning else { return }
        if tasks.isRunning {
            showToast(t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
            return
        }
        guard let project = project, let plan = currentBuildPlan() else { return }
        if let blocker = buildStartBlocker() {
            showToast(blocker)
            return
        }
        guard let sidecar = requireSidecar() else {
            buildError = sidecarError
            return
        }
        let args = CommandArgs.buildArgs(plan)
        let generation = projectGeneration
        build = BuildUiState()
        buildError = nil
        buildRunning = true
        startLastTask("polypack build")
        tasks.begin(title: "polypack build", detail: t("build.running")) { [weak self] in
            self?.buildHandle?.cancel()
        }
        do {
            buildHandle = try sidecar.stream(
                args: args,
                cwd: project.root,
                extraPath: settings.extraPath,
                envOverrides: settings.envOverrides,
                onEvent: { [weak self] event, raw in
                    self?.applyBuildEvent(event, raw: raw, generation: generation)
                },
                onFinish: { [weak self] outcome in
                    self?.finishBuild(outcome: outcome, generation: generation)
                }
            )
        } catch {
            buildRunning = false
            buildError = problem(from: error)
            endLastTask("polypack build")
            tasks.finish(state: .failed, detail: problemTitle(buildError ?? problem(from: error)))
        }
    }

    func cancelBuild() {
        guard buildRunning else { return }
        tasks.cancel()
    }

    private func applyBuildEvent(_ event: JSONValue, raw: String, generation: Int) {
        guard buildRunning, generation == projectGeneration else { return }
        build.apply(event)
        tasks.appendLog(raw)
        if let name = event.nonEmpty("event") {
            if let stage = event.nonEmpty("stage") {
                tasks.setDetail("\(name) · \(stage)")
            } else if let target = event.nonEmpty("target") {
                tasks.setDetail("\(name) · \(target)")
            } else {
                tasks.setDetail(name)
            }
        }
    }

    private func finishBuild(outcome: StreamOutcome, generation: Int) {
        buildHandle = nil
        buildRunning = false
        guard generation == projectGeneration else {
            let state: TaskRunState = outcome.cancelled ? .cancelled : (outcome.success ? .succeeded : .failed)
            endLastTask("polypack build")
            tasks.finish(state: state, detail: t(state.labelKey))
            return
        }
        let exitOk = outcome.success && !outcome.cancelled
        let result = build.finish(exitOk: exitOk, exitCode: outcome.exitCode, stderr: outcome.stderrTail, cancelled: outcome.cancelled)
        if result.status == .failed {
            buildError = problem(failure: result.error, stderr: result.stderrTail)
        } else {
            buildError = nil
        }
        let state = TaskRunState.from(result.status)
        let detail = buildFinishDetail(result)
        endLastTask("polypack build")
        tasks.finish(state: state, detail: detail)
        refreshHistory(force: true)
        notifyTaskFinished(state: state)
    }

    private func buildFinishDetail(_ result: BuildOutcome) -> String {
        let artifacts = build.artifacts.count
        let base = t(stateFrom(result.status).labelKey)
        if artifacts > 0 {
            return "\(base) · \(artifacts) \(t("build.artifact", zh: "产物", en: "artifact(s)"))"
        }
        return base
    }

    private func stateFrom(_ status: TaskStatus) -> TaskRunState {
        TaskRunState.from(status)
    }

    func problem(failure: Failure?, stderr: String = "") -> Problem {
        guard let failure = failure else {
            return problemFromOutput(stderr: stderr)
        }
        return Problem(
            code: failure.code,
            rawMessage: failure.message,
            rawHint: failure.hint,
            rawStderr: stderr.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : stderr
        )
    }

    // MARK: - Verify

    func currentVerifyScope() -> (scope: VerifyScope, targets: [String])? {
        guard let project = project else { return nil }
        if project.summary.isWorkspace {
            if let member = verifyScopeMember {
                return (.member(member), [])
            }
            return (.workspace, [])
        }
        let selected = verifyChoices().filter { verifyTargets.contains($0.id) && $0.available }.map { $0.id }
        if selected.isEmpty { return nil }
        return (.single, selected)
    }

    var canStartVerify: Bool {
        !verifyRunning && !tasks.isRunning && currentVerifyScope() != nil
    }

    func startVerify(withSbom: Bool) {
        guard !verifyRunning else { return }
        if tasks.isRunning {
            showToast(t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
            return
        }
        guard let project = project else { return }
        guard let selection = currentVerifyScope() else {
            showToast(t("app.verify_no_targets", zh: "请至少选择一个目标。", en: "Select at least one target."))
            return
        }
        guard let sidecar = requireSidecar() else {
            verifyError = sidecarError
            return
        }
        let options = VerifyOptions(
            reproducible: verifyOptions.reproducible,
            allowSkipped: verifyOptions.allowSkipped,
            sbom: withSbom
        )
        let args = VerifyArgs.build(config: project.configPath.path, scope: selection.scope, targets: selection.targets, options: options)
        let generation = projectGeneration
        verify = VerifyUiState()
        verifyError = nil
        verifyRunning = true
        startLastTask("polypack verify")
        tasks.begin(title: "polypack verify", detail: t("verify.title")) { [weak self] in
            self?.verifyHandle?.cancel()
        }
        do {
            verifyHandle = try sidecar.stream(
                args: args,
                cwd: project.root,
                extraPath: settings.extraPath,
                envOverrides: settings.envOverrides,
                onEvent: { [weak self] event, raw in
                    self?.applyVerifyEvent(event, raw: raw, generation: generation)
                },
                onFinish: { [weak self] outcome in
                    self?.finishVerify(outcome: outcome, generation: generation)
                }
            )
        } catch {
            verifyRunning = false
            verifyError = problem(from: error)
            endLastTask("polypack verify")
            tasks.finish(state: .failed, detail: problemTitle(verifyError ?? problem(from: error)))
        }
    }

    func cancelVerify() {
        guard verifyRunning else { return }
        tasks.cancel()
    }

    private func applyVerifyEvent(_ event: JSONValue, raw: String, generation: Int) {
        guard verifyRunning, generation == projectGeneration else { return }
        verify.apply(event)
        tasks.appendLog(raw)
        if let name = event.nonEmpty("event") {
            if let target = event.nonEmpty("target") {
                tasks.setDetail("\(name) · \(target)")
            } else {
                tasks.setDetail(name)
            }
        }
    }

    private func finishVerify(outcome: StreamOutcome, generation: Int) {
        verifyHandle = nil
        verifyRunning = false
        guard generation == projectGeneration else {
            let state: TaskRunState = outcome.cancelled ? .cancelled : (outcome.success ? .succeeded : .failed)
            endLastTask("polypack verify")
            tasks.finish(state: state, detail: t(state.labelKey))
            return
        }
        let exitOk = outcome.success && !outcome.cancelled
        let result = verify.finish(exitOk: exitOk, exitCode: outcome.exitCode, stderr: outcome.stderrTail, cancelled: outcome.cancelled)
        if result.status == .failed {
            verifyError = problem(failure: result.error, stderr: result.stderrTail)
        } else {
            verifyError = nil
        }
        let state = TaskRunState.from(result.status)
        endLastTask("polypack verify")
        tasks.finish(state: state, detail: t(state.labelKey))
        refreshHistory(force: true)
        notifyTaskFinished(state: state)
    }

    func openSBOM() {
        guard let project = project else { return }
        let targetIds = verify.targets.map { $0.id }
        guard !targetIds.isEmpty else { return }
        let members = project.summary.isWorkspace ? project.summary.workspaceMembers : []
        guard let dir = SbomPaths.outputDir(root: project.root, workspaceMembers: members, targets: targetIds),
              FileManager.default.fileExists(atPath: dir.path) else {
            showToast(t("app.sbom_missing", zh: "尚未生成 SBOM 目录。", en: "No SBOM directory has been generated yet."))
            return
        }
        NSWorkspace.shared.open(dir)
    }

    // MARK: - Compact-page runner

    @discardableResult
    func runCommand(
        title: String,
        args: [String],
        cwd: URL? = nil,
        taskEnv: [String: String] = [:],
        onEvent: ((JSONValue) -> Void)? = nil,
        onFinish: ((StreamOutcome) -> Void)? = nil
    ) -> Bool {
        if tasks.isRunning {
            showToast(t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
            return false
        }
        guard let sidecar = requireSidecar() else { return false }
        let workDir = cwd ?? project?.root ?? URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
        runnerGeneration += 1
        let generation = runnerGeneration
        runner = CommandRunnerState(running: true, title: title, generation: generation)
        runnerFinishHandler = onFinish
        tasks.begin(title: title, detail: "") { [weak self] in
            self?.runnerHandle?.cancel()
        }
        do {
            runnerHandle = try sidecar.stream(
                args: args,
                cwd: workDir,
                taskEnv: taskEnv,
                extraPath: settings.extraPath,
                envOverrides: settings.envOverrides,
                onEvent: { [weak self] event, raw in
                    self?.applyRunnerEvent(event, raw: raw, generation: generation, onEvent: onEvent)
                },
                onFinish: { [weak self] outcome in
                    self?.finishRunner(outcome: outcome, generation: generation)
                }
            )
            return true
        } catch {
            runner.running = false
            runner.status = .failed
            runner.error = problem(from: error)
            runnerFinishHandler = nil
            tasks.finish(state: .failed, detail: problemTitle(runner.error ?? problem(from: error)))
            return false
        }
    }

    private func applyRunnerEvent(_ event: JSONValue, raw: String, generation: Int, onEvent: ((JSONValue) -> Void)?) {
        guard generation == runner.generation else { return }
        runner.lines.append(raw)
        runner.events.append(event)
        if runner.lines.count > 5000 { runner.lines.removeFirst(runner.lines.count - 5000) }
        if runner.events.count > 5000 { runner.events.removeFirst(runner.events.count - 5000) }
        tasks.appendLog(raw)
        if let name = event.nonEmpty("event") { tasks.setDetail(name) }
        onEvent?(event)
    }

    private func finishRunner(outcome: StreamOutcome, generation: Int) {
        guard generation == runner.generation else { return }
        runnerHandle = nil
        runner.running = false
        runner.exitCode = outcome.exitCode
        runner.stderrTail = outcome.stderrTail
        let state: TaskRunState
        if outcome.cancelled {
            runner.status = .cancelled
            state = .cancelled
        } else if outcome.success {
            runner.status = .done
            state = .succeeded
        } else {
            runner.status = .failed
            runner.error = problemFromOutput(stderr: outcome.stderrTail, exitCode: outcome.exitCode)
            state = .failed
        }
        tasks.finish(state: state, detail: t(state.labelKey))
        let handler = runnerFinishHandler
        runnerFinishHandler = nil
        handler?(outcome)
    }

    func cancelRunner() {
        guard runner.running else { return }
        tasks.cancel()
    }

    func dismissRunner() {
        guard !runner.running else { return }
        runner = CommandRunnerState()
    }
}
