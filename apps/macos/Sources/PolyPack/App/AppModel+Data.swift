import Foundation

/// One-shot sidecar reads (project validation, doctor, targets catalog, history)
/// and the selection state derived from them.
extension AppModel {
    // MARK: - Workspace

    func workspaceChoices() -> [WorkspaceMemberChoice] {
        guard let project = project, project.summary.isWorkspace else { return [] }
        return Workspace.memberChoices(root: project.root, members: project.summary.workspaceMembers)
    }

    // MARK: - Project validation

    func validateProject() {
        guard let project = project else { return }
        guard let sidecar = requireSidecar() else {
            validationError = sidecarError
            return
        }
        let generation = projectGeneration
        let configPath = project.configPath.path
        let cwd = project.root
        let extraPath = settings.extraPath
        let envOverrides = settings.envOverrides
        validationRunning = true
        validationError = nil
        validationStale = false
        Task { [weak self] in
            do {
                let output = try await sidecar.runJSON(
                    args: ConfigValidation.args(config: configPath),
                    cwd: cwd,
                    extraPath: extraPath,
                    envOverrides: envOverrides
                )
                DispatchQueue.main.async {
                    guard let self = self, generation == self.projectGeneration else { return }
                    self.validationRunning = false
                    if let parsed = ConfigValidation.fromEvents(output.events) {
                        self.validation = parsed
                        self.validationError = nil
                    } else if output.cancelled {
                        self.validationError = Problem(service: ServiceError(zh: "校验已取消", en: "Validation cancelled"))
                    } else {
                        self.validationError = self.problemFromOutput(stderr: output.stderrTail, exitCode: output.exitCode)
                    }
                    self.syncBuildSelection()
                    self.refreshVerifySelection()
                }
            } catch {
                DispatchQueue.main.async {
                    guard let self = self, generation == self.projectGeneration else { return }
                    self.validationRunning = false
                    self.validationError = self.problem(from: error)
                }
            }
        }
    }

    // MARK: - Doctor

    func runDoctor() {
        guard let sidecar = requireSidecar() else {
            doctorError = sidecarError
            return
        }
        let generation = projectGeneration
        let configPath = project?.configPath.path
        let cwd = project?.root ?? URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
        let extraPath = settings.extraPath
        let envOverrides = settings.envOverrides
        doctorRunning = true
        doctorError = nil
        Task { [weak self] in
            do {
                let output = try await sidecar.runJSON(
                    args: DoctorReport.args(config: configPath),
                    cwd: cwd,
                    extraPath: extraPath,
                    envOverrides: envOverrides
                )
                DispatchQueue.main.async {
                    guard let self = self, generation == self.projectGeneration else { return }
                    self.doctorRunning = false
                    if let report = DoctorReport.fromEvents(output.events) {
                        self.doctor = report
                        self.doctorError = nil
                    } else if output.cancelled {
                        self.doctorError = Problem(service: ServiceError(zh: "环境检测已取消", en: "Doctor cancelled"))
                    } else {
                        self.doctorError = self.problemFromOutput(stderr: output.stderrTail, exitCode: output.exitCode)
                    }
                    self.syncBuildSelection()
                    self.refreshVerifySelection()
                }
            } catch {
                DispatchQueue.main.async {
                    guard let self = self, generation == self.projectGeneration else { return }
                    self.doctorRunning = false
                    self.doctorError = self.problem(from: error)
                }
            }
        }
    }

    // MARK: - Targets catalog

    func loadTargetsCatalog() {
        guard let sidecar = requireSidecar() else {
            catalogError = sidecarError
            return
        }
        let cwd = project?.root ?? URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
        let extraPath = settings.extraPath
        let envOverrides = settings.envOverrides
        catalogLoading = true
        catalogError = nil
        Task { [weak self] in
            do {
                let output = try await sidecar.runJSON(
                    args: TargetsCatalog.args(),
                    cwd: cwd,
                    extraPath: extraPath,
                    envOverrides: envOverrides
                )
                DispatchQueue.main.async {
                    guard let self = self else { return }
                    self.catalogLoading = false
                    if let parsed = TargetsCatalog.fromEvents(output.events) {
                        self.catalog = parsed
                        self.catalogError = nil
                    } else if output.cancelled {
                        self.catalogError = Problem(service: ServiceError(zh: "读取目标列表已取消", en: "Loading targets cancelled"))
                    } else {
                        self.catalogError = self.problemFromOutput(stderr: output.stderrTail, exitCode: output.exitCode)
                    }
                    self.syncBuildSelection()
                    self.refreshVerifySelection()
                }
            } catch {
                DispatchQueue.main.async {
                    guard let self = self else { return }
                    self.catalogLoading = false
                    self.catalogError = self.problem(from: error)
                }
            }
        }
    }

    // MARK: - Build target selection

    func currentWorkspaceMember() -> WorkspaceMemberChoice? {
        guard let id = buildWorkspaceMember else { return nil }
        return workspaceChoices().first { $0.id == id }
    }

    func buildChoices() -> [TargetChoice] {
        guard let project = project else { return [] }
        if project.summary.isWorkspace {
            guard let member = currentWorkspaceMember(), member.hasConfig else { return [] }
            return TargetQueries.targetChoices(
                declared: member.declaredTargets,
                catalog: catalog,
                doctor: doctor,
                pluginIds: member.pluginIds,
                hostOS: Platform.hostOS
            )
        }
        return TargetQueries.targetChoices(
            declared: project.summary.declaredTargets,
            catalog: catalog,
            doctor: doctor,
            pluginIds: project.pluginIds,
            hostOS: Platform.hostOS
        )
    }

    func buildDeclaredTargets() -> [String] {
        guard let project = project else { return [] }
        if project.summary.isWorkspace {
            return currentWorkspaceMember()?.declaredTargets ?? []
        }
        return project.summary.declaredTargets
    }

    /// True when the selected workspace member has no readable `polypack.toml`.
    func buildMemberConfigMissing() -> Bool {
        guard let project = project, project.summary.isWorkspace else { return false }
        guard let member = currentWorkspaceMember() else { return false }
        return !member.hasConfig
    }

    /// Recompute choices and keep/initialize checked targets like the Linux client:
    /// switching project or member resets to defaults; within the same project,
    /// existing check states survive and new choices get their defaults.
    func syncBuildSelection(force: Bool = false) {
        guard let project = project else {
            buildChoicesSignature = ""
            buildProjectKey = ""
            buildKnownIds = []
            buildSelectedTargets = []
            buildAllReachable = false
            buildWorkspaceMember = nil
            return
        }
        let members = workspaceChoices()
        if project.summary.isWorkspace {
            if let selected = buildWorkspaceMember, !members.contains(where: { $0.id == selected }) {
                buildWorkspaceMember = nil
            }
        } else {
            buildWorkspaceMember = nil
        }
        let choices = buildChoices()
        let declared = buildDeclaredTargets()
        let projectKey: String
        if project.summary.isWorkspace {
            if let member = buildWorkspaceMember {
                projectKey = "member:\(project.configPath.path):\(member)"
            } else {
                projectKey = "ws-all:\(project.configPath.path)"
            }
        } else {
            projectKey = "app:\(project.configPath.path)"
        }
        var sig = "\(projectKey)|\(declared.joined(separator: ","))|\(choices.count)"
        for choice in choices {
            sig += "|\(choice.id):\(choice.format):\(choice.supportedFormats.joined(separator: ",")):\(choice.available):\(choice.recommended):\(String(describing: choice.reason))"
        }
        if !force && sig == buildChoicesSignature { return }
        let sameProject = !force && projectKey == buildProjectKey
        let defaults = TargetQueries.defaultSelected(choices: choices, fromDeclared: !declared.isEmpty)
        let ids = Set(choices.map { $0.id })
        if !sameProject {
            buildAllReachable = false
            buildSelectedTargets = Set(defaults)
        } else {
            var next = buildSelectedTargets.intersection(ids)
            for choice in choices where !buildKnownIds.contains(choice.id) {
                if choice.available && defaults.contains(choice.id) { next.insert(choice.id) }
            }
            buildSelectedTargets = next
        }
        buildKnownIds = ids
        buildChoicesSignature = sig
        buildProjectKey = projectKey
    }

    func toggleBuildTarget(_ id: String, on: Bool) {
        // Manual edits switch from "--target all" to an explicit target list.
        buildAllReachable = false
        if on {
            buildSelectedTargets.insert(id)
        } else {
            buildSelectedTargets.remove(id)
        }
    }

    func setBuildAllReachable(_ on: Bool) {
        buildAllReachable = on
        if on {
            let choices = buildChoices()
            buildSelectedTargets = Set(choices.filter { $0.available }.map { $0.id })
        }
    }

    func selectAllReachableTargets() {
        setBuildAllReachable(true)
    }

    func setWorkspaceMember(_ id: String?) {
        guard buildWorkspaceMember != id else { return }
        buildWorkspaceMember = id
        syncBuildSelection()
    }

    // MARK: - Verify target selection

    func verifyChoices() -> [TargetChoice] {
        guard let project = project, !project.summary.isWorkspace else { return [] }
        return TargetQueries.targetChoices(
            declared: project.summary.declaredTargets,
            catalog: catalog,
            doctor: doctor,
            pluginIds: project.pluginIds,
            hostOS: Platform.hostOS
        )
    }

    func refreshVerifySelection(force: Bool = false) {
        guard let project = project else {
            verifyTargets = []
            verifyScopeMember = nil
            verifyKnownIds = []
            return
        }
        if project.summary.isWorkspace {
            let ids = workspaceChoices().map { $0.id }
            if let member = verifyScopeMember, !ids.contains(member) {
                verifyScopeMember = nil
            }
            verifyTargets = []
            verifyKnownIds = []
            return
        }
        verifyScopeMember = nil
        let choices = verifyChoices()
        let declared = project.summary.declaredTargets
        let defaults = TargetQueries.defaultSelected(choices: choices, fromDeclared: !declared.isEmpty)
        let ids = Set(choices.map { $0.id })
        if force {
            verifyTargets = Set(defaults)
            verifyKnownIds = ids
            return
        }
        var next = verifyTargets.intersection(ids)
        for choice in choices where !verifyKnownIds.contains(choice.id) {
            if choice.available && defaults.contains(choice.id) { next.insert(choice.id) }
        }
        verifyTargets = next
        verifyKnownIds = ids
    }

    func toggleVerifyTarget(_ id: String, on: Bool) {
        if on {
            verifyTargets.insert(id)
        } else {
            verifyTargets.remove(id)
        }
    }

    // MARK: - History

    func refreshHistory(force: Bool) {
        guard let project = project else {
            if !historyGroups.isEmpty || historyError != nil {
                historyScoped = ScopedHistory()
                historyGroups = []
                historyError = nil
                lastHistorySignature = nil
            }
            return
        }
        let signature = HistoryService.historySignature(root: project.root)
        if !force && signature == lastHistorySignature { return }
        let scoped = HistoryService.loadHistoryScoped(root: project.root)
        lastHistorySignature = HistoryService.historySignature(root: project.root)
        historyScoped = scoped
        historyError = scoped.error
        if !scoped.workspace {
            historyMemberFilter = nil
        } else if let member = historyMemberFilter, !scoped.members.contains(where: { $0.id == member }) {
            historyMemberFilter = nil
        }
        let targets = HistoryService.availableTargets(records: scoped.records, memberFilter: historyMemberFilter)
        if let filter = historyTargetFilter, !targets.contains(filter) {
            historyTargetFilter = nil
        }
        rebuildHistoryGroups()
    }

    func rebuildHistoryGroups() {
        historyGroups = HistoryService.aggregateScoped(
            records: historyScoped.records,
            limit: 20,
            targetFilter: historyTargetFilter,
            memberFilter: historyMemberFilter
        )
    }

    func setHistoryTargetFilter(_ target: String?) {
        guard historyTargetFilter != target else { return }
        historyTargetFilter = target
        rebuildHistoryGroups()
    }

    func setHistoryMemberFilter(_ member: String?) {
        guard historyMemberFilter != member else { return }
        historyMemberFilter = member
        // A target filter may not exist inside the newly selected member.
        let targets = HistoryService.availableTargets(records: historyScoped.records, memberFilter: member)
        if let filter = historyTargetFilter, !targets.contains(filter) {
            historyTargetFilter = nil
        }
        rebuildHistoryGroups()
    }

    func historyAvailableTargets() -> [String] {
        HistoryService.availableTargets(records: historyScoped.records, memberFilter: historyMemberFilter)
    }

    /// Recent build entries for the home page (newest first, across targets).
    func recentHistoryRecords(limit: Int = 5) -> [MemberRecord] {
        let sorted = historyScoped.records.sorted { a, b in
            if a.record.ts != b.record.ts { return a.record.ts > b.record.ts }
            if a.record.buildId != b.record.buildId { return a.record.buildId > b.record.buildId }
            return a.record.target < b.record.target
        }
        return Array(sorted.prefix(limit))
    }

    // MARK: - Credentials helpers

    func credentialRows() -> [ProfileRow] {
        guard let project = project else {
            return CredentialProfiles.collectProfiles(declaredTargets: nil, configText: nil, saved: settings.credentialProfiles)
        }
        let declared: [String]? = project.summary.isWorkspace ? nil : project.summary.declaredTargets
        return CredentialProfiles.collectProfiles(
            declaredTargets: declared,
            configText: project.configText,
            saved: settings.credentialProfiles
        )
    }

    func currentEnvState() -> EnvState {
        let tokenValue = try? keychain.get(account: Keychain.vaultTokenAccount)
        let hasToken = !((tokenValue ?? "").trimmingCharacters(in: .whitespacesAndNewlines)).isEmpty
        return EnvState(envOverrides: settings.envOverrides, vaultToken: hasToken)
    }
}
