import Foundation
import AppKit

extension AppModel {
    func reveal(path url: URL) {
        let fm = FileManager.default
        if fm.fileExists(atPath: url.path) {
            NSWorkspace.shared.activateFileViewerSelecting([url])
        } else {
            let parent = url.deletingLastPathComponent()
            if fm.fileExists(atPath: parent.path) { NSWorkspace.shared.open(parent) }
        }
    }

    /// Reveal an artifact path only if it resolves safely inside the project root.
    func revealArtifact(_ path: String, root: URL? = nil) {
        guard let base = root ?? project?.root,
              let url = HistoryService.resolveArtifact(root: base, artifact: path) else { return }
        reveal(path: url)
    }

    func openPathInFinder(_ path: String) {
        let expanded = Platform.expandTildePath(path.trimmingCharacters(in: .whitespacesAndNewlines))
        guard !expanded.isEmpty, expanded.hasPrefix("/") else { return }
        reveal(path: URL(fileURLWithPath: expanded))
    }

    func copyToPasteboard(_ text: String, toastText: String? = nil) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        showToast(toastText ?? t("common.copy_command", zh: "已复制", en: "Copied"))
    }

    // MARK: - Login shell PATH

    func importShellPath() {
        guard !importingPath else { return }
        importingPath = true
        settingsError = nil
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = AppModel.loginShellPath()
            DispatchQueue.main.async {
                guard let self = self else { return }
                self.importingPath = false
                switch result {
                case .success(let entries):
                    let baseline = Set(
                        Sidecar.defaultPath.split(separator: ":").map(String.init)
                            + (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":").map(String.init)
                    )
                    var merged = self.settings.extraPath
                    for entry in entries where !baseline.contains(entry) && !merged.contains(entry) {
                        merged.append(entry)
                    }
                    self.updateSettings { $0.extraPath = merged }
                    self.showToast(self.t("settings.path_augment"))
                case .failure(let error):
                    self.settingsError = self.problem(from: error)
                }
            }
        }
    }

    private static func loginShellPath() -> Result<[String], ServiceError> {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/zsh")
        process.arguments = ["-lic", "printf '%s' \"$PATH\""]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        do {
            try process.run()
        } catch {
            return .failure(ServiceError(
                zh: "无法运行登录 Shell：\(error.localizedDescription)",
                en: "Cannot run the login shell: \(error.localizedDescription)"
            ))
        }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let output = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        if process.terminationStatus != 0 || output.isEmpty {
            return .failure(ServiceError(
                zh: "登录 Shell 未返回 PATH（退出码 \(process.terminationStatus)）",
                en: "The login shell returned no PATH (exit code \(process.terminationStatus))"
            ))
        }
        let entries = output.split(separator: ":").map(String.init).filter { !$0.isEmpty && $0.hasPrefix("/") }
        return .success(entries)
    }

    // MARK: - Diagnostics

    func diagnosticsText() -> String {
        var lines: [String] = []
        lines.append("PolyPack macOS diagnostics")
        lines.append("generated_at: \(ISO8601DateFormatter().string(from: Date()))")
        lines.append("gui_version: \(AppInfo.version)")
        lines.append("cli_version: \(cliVersion ?? "-")")
        lines.append("sidecar: \(sidecarPath ?? "-")")
        if let error = sidecarError {
            lines.append("sidecar_error: \(problemTitle(error))")
        }
        lines.append("platform: macOS \(ProcessInfo.processInfo.operatingSystemVersionString)")
        lines.append("language: \(lang) (mode=\(settings.lang))")
        lines.append("theme: \(settings.theme)")
        lines.append("mode: \(settings.mode) profile=\(settings.defaultProfile)")
        if let project = project {
            lines.append("project_root: \(project.root.path)")
            lines.append("project_config: \(project.configPath.path)")
            lines.append("project_kind: \(project.summary.isWorkspace ? "workspace" : "app")")
        } else {
            lines.append("project: -")
        }
        if let doctor = doctor {
            lines.append("doctor: found=\(doctor.summary.found) missing=\(doctor.summary.missing) probes=\(doctor.summary.probes) targets_ready=\(doctor.summary.targetsReady)")
            lines.append("doctor_missing: \(doctor.probes.filter { $0.found == nil }.map { $0.id }.joined(separator: ","))")
        } else {
            lines.append("doctor: -")
        }
        lines.append("env_overrides: \(settings.envOverrides.keys.sorted().map { "\($0)=\(settings.envOverrides[$0] ?? "")" }.joined(separator: " "))")
        lines.append("extra_path: \(settings.extraPath.joined(separator: ":"))")
        lines.append("credential_profiles: \(settings.credentialProfiles.joined(separator: ","))")
        lines.append("last_task_status: \(tasks.active.map { $0.state.rawValue } ?? "-")")
        lines.append("")
        lines.append("recent_logs:")
        lines.append(contentsOf: tasks.logLines.suffix(200).map { $0.text })
        return Redact.scrubSecrets(lines.joined(separator: "\n"))
    }

    func copyDiagnostics() {
        let text = diagnosticsText()
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        showToast(t("common.copy_diagnostics", zh: "已复制脱敏诊断", en: "Redacted diagnostics copied"))
    }

    func exportDiagnostics(to url: URL) {
        do {
            try AtomicFile.write(Data((diagnosticsText() + "\n").utf8), to: url, mode: 0o600)
            showToast(t("settings.export_diagnostics", zh: "已导出脱敏诊断包", en: "Redacted diagnostics exported"))
        } catch {
            settingsError = problem(from: error)
        }
    }

    func openLogFolder() {
        tasks.flushLogFile()
        tasks.openLogFolder()
    }

    // MARK: - Quit guard

    func hasRunningTask() -> Bool { tasks.isRunning }

    func cancelAllTasks() {
        if buildRunning { buildHandle?.cancel() }
        if verifyRunning { verifyHandle?.cancel() }
        tasks.cancel()
    }
}
