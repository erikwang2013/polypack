import Foundation
import AppKit
import Combine

enum NavSection: String, CaseIterable, Identifiable {
    case workbench, build, signing, publish, extend, records, settings

    var id: String { rawValue }
    var titleKey: String { "nav.section.\(rawValue)" }

    var pages: [AppPage] {
        AppPage.allCases.filter { $0.section == self }
    }
}

enum AppPage: String, CaseIterable, Identifiable, Hashable {
    case home, project, build, verify, bridge, signing, publish, release, deploy, plugins, targets, farm, toolbox, history, settings

    var id: String { rawValue }
    var titleKey: String { "nav.\(rawValue)" }

    var section: NavSection {
        switch self {
        case .home, .project: return .workbench
        case .build, .verify, .bridge: return .build
        case .signing: return .signing
        case .publish, .release, .deploy: return .publish
        case .plugins, .targets, .farm, .toolbox: return .extend
        case .history: return .records
        case .settings: return .settings
        }
    }

    var icon: String {
        switch self {
        case .home: return "house"
        case .project: return "folder"
        case .build: return "hammer"
        case .verify: return "checkmark.shield"
        case .bridge: return "arrow.left.arrow.right"
        case .signing: return "key"
        case .publish: return "paperplane"
        case .release: return "shippingbox"
        case .deploy: return "network"
        case .plugins: return "puzzlepiece.extension"
        case .targets: return "square.grid.2x2"
        case .farm: return "server.rack"
        case .toolbox: return "wrench.and.screwdriver"
        case .history: return "clock.arrow.circlepath"
        case .settings: return "gearshape"
        }
    }

    /// ⌘1…⌘9 destinations.
    static let shortcutPages: [AppPage] = [.home, .project, .build, .verify, .targets, .history, .signing, .publish, .settings]
}

/// Localized problem model: primary text comes from the error-code catalog (or an
/// app-level ServiceError); raw CLI diagnostics stay inside "technical details".
struct Problem: Equatable {
    var code: String? = nil
    var rawMessage: String? = nil
    var rawHint: String? = nil
    var rawStderr: String? = nil
    var service: ServiceError? = nil
}

struct CommandRunnerState: Equatable {
    var running = false
    var title = ""
    var lines: [String] = []
    var events: [JSONValue] = []
    var stderrTail = ""
    var exitCode: Int32? = nil
    var status: TaskStatus? = nil
    var error: Problem? = nil
    var generation = 0
}

final class AppModel: ObservableObject {
    static let shared = AppModel()

    let localizer = Localizer.shared
    let tasks = TaskCenter()
    let keychain: KeychainBackend
    let settingsURL: URL
    private let sidecarLocator: () throws -> Sidecar

    @Published var settings: Settings
    @Published var page: AppPage = .home
    @Published var project: OpenedProject?
    @Published var projectError: Problem?
    @Published var projectNotice: String?
    @Published var validation: ConfigValidation?
    @Published var validationRunning = false
    @Published var validationError: Problem?
    @Published var validationStale = false
    @Published var doctor: DoctorReport?
    @Published var doctorRunning = false
    @Published var doctorError: Problem?
    @Published var catalog: TargetsCatalog?
    @Published var catalogLoading = false
    @Published var catalogError: Problem?
    @Published var cliVersion: String?
    @Published var sidecarPath: String?
    @Published var sidecarError: Problem?
    @Published var showNewProjectSheet = false
    @Published var newProjectTemplate: CommandArgs.Template? = nil
    @Published var showShortcutsSheet = false
    @Published var showAboutSheet = false
    @Published var showCommandPalette = false
    @Published var toast: String?
    @Published var settingsError: Problem?
    @Published var historyScoped = ScopedHistory()
    @Published var historyGroups: [TargetGroup] = []
    @Published var historyTargetFilter: String?
    @Published var historyMemberFilter: String?
    @Published var historyError: String?
    @Published var historyAutoRefresh = true
    @Published var importingPath = false

    // Build state
    @Published var build = BuildUiState()
    @Published var buildRunning = false
    @Published var buildError: Problem?
    @Published var buildSelectedTargets: Set<String> = []
    @Published var buildProfile = "local"
    @Published var buildAllReachable = false
    @Published var buildWorkspaceMember: String?
    var buildHandle: SidecarStreamHandle?

    // Verify state
    @Published var verify = VerifyUiState()
    @Published var verifyRunning = false
    @Published var verifyError: Problem?
    @Published var verifyScopeMember: String?
    @Published var verifyTargets: Set<String> = []
    @Published var verifyOptions = VerifyOptions()
    var verifyHandle: SidecarStreamHandle?

    // Compact-page runner state
    @Published var runner = CommandRunnerState()
    @Published var devURL: String?
    @Published var devActive = false
    @Published var farmWorkerActive = false
    @Published var farmWorkerStatus = ""
    var runnerHandle: SidecarStreamHandle?
    var runnerFinishHandler: ((StreamOutcome) -> Void)?
    var runnerGeneration = 0

    // Internal
    var projectGeneration = 0
    var buildChoicesSignature = ""
    var buildProjectKey = ""
    var buildKnownIds: Set<String> = []
    var verifyKnownIds: Set<String> = []
    var windowConfigured = false
    private var lastHistorySignature: String?
    private var historyTimer: Timer?
    private var toastWorkItem: DispatchWorkItem?
    private var launched = false

    init(
        settingsURL: URL = Settings.defaultURL,
        keychain: KeychainBackend = SecurityKeychain(),
        sidecarLocator: @escaping () throws -> Sidecar = { try Sidecar.locate() }
    ) {
        self.settingsURL = settingsURL
        self.keychain = keychain
        self.sidecarLocator = sidecarLocator
        let loaded = Settings.load(from: settingsURL)
        self.settings = loaded
        self.buildProfile = loaded.defaultProfile
        let sidecar = try? resolveSidecar()
        if let sidecar = sidecar {
            Task { [weak self] in
                let version = await sidecar.version()
                DispatchQueue.main.async { self?.cliVersion = version }
            }
        }
    }

    // MARK: - Localization

    var lang: String { Settings.resolveLanguage(mode: settings.lang) }
    var isZh: Bool { lang == "zh" }

    func t(_ key: String) -> String {
        localizer.text(key, lang: lang)
    }

    func t(_ key: String, zh: String, en: String) -> String {
        localizer.text(key, lang: lang, zh: zh, en: en)
    }

    func stateLabel(_ state: TaskRunState) -> String { t(state.labelKey) }

    // MARK: - Sidecar

    @discardableResult
    func resolveSidecar() throws -> Sidecar {
        do {
            let sidecar = try sidecarLocator()
            sidecarPath = sidecar.path.path
            sidecarError = nil
            return sidecar
        } catch {
            sidecarPath = nil
            sidecarError = problem(from: error)
            throw error
        }
    }

    func requireSidecar() -> Sidecar? {
        do {
            return try resolveSidecar()
        } catch {
            return nil
        }
    }

    // MARK: - Problems

    func problem(from error: Error) -> Problem {
        if let service = error as? ServiceError { return Problem(service: service) }
        let text = error.localizedDescription
        return Problem(service: ServiceError(zh: text, en: text))
    }

    func problemFromOutput(code: String? = nil, message: String? = nil, hint: String? = nil, stderr: String, exitCode: Int32? = nil) -> Problem {
        if let diag = ErrorCodes.parseStderrDiagnostic(stderr) {
            return Problem(code: diag.code, rawMessage: diag.message, rawHint: hint, rawStderr: stderr)
        }
        if let code = code {
            return Problem(code: code, rawMessage: message, rawHint: hint, rawStderr: stderr.isEmpty ? nil : stderr)
        }
        let tail = stderr
            .split(whereSeparator: \.isNewline)
            .reversed()
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .first { !$0.isEmpty } ?? ""
        if tail.isEmpty {
            let codeText = exitCode.map { String($0) } ?? "?"
            return Problem(service: ServiceError(
                zh: "命令执行失败（退出码 \(codeText)）",
                en: "Command failed (exit code \(codeText))"
            ))
        }
        return Problem(rawMessage: String(tail), rawStderr: stderr)
    }

    func problemTitle(_ problem: Problem) -> String {
        if let service = problem.service { return service.text(lang: lang) }
        if let code = problem.code, let info = ErrorCodes.shared.describe(code: code, lang: lang) {
            return info.title
        }
        return t("error.title")
    }

    func problemAction(_ problem: Problem) -> String? {
        guard problem.service == nil, let code = problem.code,
              let info = ErrorCodes.shared.describe(code: code, lang: lang), !info.action.isEmpty else { return nil }
        return info.action
    }

    func problemDetails(_ problem: Problem) -> String {
        if let service = problem.service {
            let text = service.text(lang: lang)
            var parts: [String] = []
            let stderr = problem.rawStderr?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if !stderr.isEmpty { parts.append(stderr) }
            if parts.isEmpty { parts.append(text) }
            return Redact.scrubSecrets(parts.joined(separator: "\n"))
        }
        var parts: [String] = []
        if let code = problem.code { parts.append("\(t("error.code")): \(code)") }
        if let raw = problem.rawMessage, !raw.isEmpty { parts.append(raw) }
        if let hint = problem.rawHint, !hint.isEmpty { parts.append("\(t("error.hint")): \(hint)") }
        if let stderr = problem.rawStderr, !stderr.isEmpty {
            parts.append(stderr.trimmingCharacters(in: .whitespacesAndNewlines))
        }
        return Redact.scrubSecrets(parts.joined(separator: "\n"))
    }

    // MARK: - Settings

    func saveSettings() {
        var next = settings
        next.normalize()
        do {
            try Settings.save(next, to: settingsURL)
            settingsError = nil
            if next != settings { settings = next }
        } catch {
            settingsError = problem(from: error)
        }
    }

    func updateSettings(_ body: (inout Settings) -> Void) {
        var next = settings
        body(&next)
        next.normalize()
        settings = next
        saveSettings()
    }

    func setTheme(_ theme: String) { updateSettings { $0.theme = theme } }
    func setLanguageMode(_ mode: String) { updateSettings { $0.lang = mode } }
    func setStartup(_ mode: String) { updateSettings { $0.startup = mode } }
    func setNotifications(_ on: Bool) { updateSettings { $0.notifications = on } }
    func setUpdateChannel(_ channel: String) { updateSettings { $0.updateChannel = channel } }
    func setBuildMode(_ mode: String) { updateSettings { $0.mode = mode } }
    func setDefaultProfile(_ profile: String) { updateSettings { $0.defaultProfile = profile } }

    func showToast(_ text: String) {
        toastWorkItem?.cancel()
        toast = text
        let item = DispatchWorkItem { [weak self] in
            self?.toast = nil
        }
        toastWorkItem = item
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5, execute: item)
    }

    // MARK: - Launch

    func onLaunch() {
        guard !launched else { return }
        launched = true
        _ = try? resolveSidecar()
        if let last = settings.lastTask {
            tasks.setStartupNotice(t(
                "app.last_task_unfinished",
                zh: "上次任务未完成：\(last.label)（状态见历史记录）",
                en: "Previous task did not finish: \(last.label) (see History)"
            ))
            updateSettings { $0.lastTask = nil }
        }
        loadTargetsCatalog()
        if let selection = Settings.startupSelection(settings) {
            openRecent(selection, record: false, restoring: true)
        }
        runDoctor()
        refreshHistory(force: true)
        startHistoryTimer()
    }

    func startHistoryTimer() {
        historyTimer?.invalidate()
        historyTimer = Timer.scheduledTimer(withTimeInterval: 3.0, repeats: true) { [weak self] _ in
            guard let self = self, self.historyAutoRefresh else { return }
            self.refreshHistory(force: false)
        }
    }

    // MARK: - Opening projects

    func openProjectFolder(_ url: URL) {
        open(url: url, isConfig: false)
    }

    func openProjectConfig(_ url: URL) {
        open(url: url, isConfig: true)
    }

    func openRecent(_ entry: RecentProject, record: Bool = false, restoring: Bool = false) {
        let url = URL(fileURLWithPath: entry.path)
        open(url: url, isConfig: entry.config, record: record, restoring: restoring)
    }

    private func open(url: URL, isConfig: Bool, record: Bool = true, restoring: Bool = false) {
        do {
            let opened = isConfig ? try ProjectService.openConfig(url) : try ProjectService.openFolder(url)
            projectGeneration += 1
            project = opened
            projectError = nil
            projectNotice = nil
            validation = nil
            validationStale = false
            validationError = nil
            build = BuildUiState()
            buildError = nil
            buildAllReachable = false
            buildWorkspaceMember = nil
            verify = VerifyUiState()
            verifyError = nil
            verifyScopeMember = nil
            buildProfile = settings.defaultProfile
            let recentPath = isConfig ? opened.configPath.path : opened.root.path
            settings.lastProject = RecentProject(path: recentPath, config: isConfig)
            if record {
                settings.recordRecent(path: recentPath, config: isConfig)
            }
            saveSettings()
            syncBuildSelection(force: true)
            refreshVerifySelection(force: true)
            refreshHistory(force: true)
            validateProject()
            runDoctor()
        } catch {
            if restoring {
                projectNotice = t(
                    "home.path_missing",
                    zh: "上次打开的工程路径不存在：\(url.path)",
                    en: "The last project path no longer exists: \(url.path)"
                )
            } else {
                projectError = problem(from: error)
            }
        }
    }

    func removeRecent(_ entry: RecentProject) {
        settings.removeRecent(path: entry.path, config: entry.config)
        saveSettings()
    }

    func recentsWithExistence() -> [(entry: RecentProject, exists: Bool)] {
        settings.recentProjects.map { entry in
            let target = entry.config ? entry.path : URL(fileURLWithPath: entry.path).appendingPathComponent(ProjectService.configFileName).path
            return (entry, FileManager.default.fileExists(atPath: target))
        }
    }

    // MARK: - Opening files & links

    func openProjectPanel() {
        if let url = FileDialogs.chooseFolder(title: t("header.open_project"), start: project?.root) {
            openProjectFolder(url)
        }
    }

    func openConfigPanel() {
        if let url = FileDialogs.chooseFile(title: t("header.open_config_file"), start: project?.root, extensions: ["toml"]) {
            openProjectConfig(url)
        }
    }

    /// Folder or config file dropped onto the window / Dock icon.
    func handleDropped(_ url: URL) {
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir) else {
            projectError = Problem(service: ServiceError(
                zh: "拖入的路径不存在：\(url.path)",
                en: "Dropped path does not exist: \(url.path)"
            ))
            return
        }
        if isDir.boolValue {
            openProjectFolder(url)
        } else {
            openProjectConfig(url)
        }
    }

    func openProjectConfigInEditor() {
        guard let url = project?.configPath else { return }
        NSWorkspace.shared.open(url)
    }

    func openURL(_ string: String) {
        guard let url = URL(string: string), let scheme = url.scheme?.lowercased(), scheme == "https" || scheme == "http" else { return }
        NSWorkspace.shared.open(url)
    }
}
