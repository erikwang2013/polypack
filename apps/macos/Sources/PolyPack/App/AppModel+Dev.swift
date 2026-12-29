import Foundation
import AppKit

extension AppModel {
    // MARK: - Dev preview

    func startDev(host: String, port: String) {
        guard let project = project else { return }
        let args: [String]
        do {
            args = try ToolboxArgs.devArgs(configPath: project.configPath.path, host: host, port: port)
        } catch {
            runner = CommandRunnerState(title: "polypack dev", status: .failed, error: problem(from: error))
            return
        }
        devURL = nil
        devActive = true
        let started = runCommand(
            title: "polypack dev",
            args: args,
            cwd: project.root,
            onEvent: { [weak self] event in
                guard let self = self else { return }
                if event.nonEmpty("event") == "dev_started", let url = event.nonEmpty("url") {
                    self.devURL = url
                } else if event.nonEmpty("event") == "dev_rebuilt" {
                    let build = event.int("build", default: 0)
                    self.showToast(self.t("app.dev_rebuilt", zh: "开发预览已重建（build \(build)）", en: "Dev preview rebuilt (build \(build))"))
                }
            },
            onFinish: { [weak self] _ in
                self?.devActive = false
                self?.devURL = nil
            }
        )
        if !started { devActive = false }
    }

    func stopDev() {
        guard devActive else { return }
        tasks.cancel()
    }

    // MARK: - Farm worker

    func startFarmWorker(_ input: FarmArgs.WorkerInput) {
        let args: [String]
        do {
            args = try FarmArgs.workerArgs(input)
        } catch {
            runner = CommandRunnerState(title: "polypack farm worker", status: .failed, error: problem(from: error))
            return
        }
        farmWorkerStatus = ""
        farmWorkerActive = true
        let started = runCommand(
            title: "polypack farm worker",
            args: args,
            onEvent: { [weak self] event in
                guard let self = self else { return }
                if let name = event.nonEmpty("event") {
                    if let action = event.nonEmpty("action") {
                        self.farmWorkerStatus = event.nonEmpty("worker_id").map { "\(name) · \(action) · \($0)" } ?? "\(name) · \(action)"
                    } else if let target = event.nonEmpty("target") {
                        self.farmWorkerStatus = "\(name) · \(target)"
                    } else {
                        self.farmWorkerStatus = name
                    }
                }
            },
            onFinish: { [weak self] _ in
                self?.farmWorkerActive = false
                self?.farmWorkerStatus = ""
            }
        )
        if !started { farmWorkerActive = false }
    }

    func stopFarmWorker() {
        guard farmWorkerActive else { return }
        tasks.cancel()
    }

    // MARK: - Task bookkeeping & notifications

    func startLastTask(_ label: String) {
        settings.beginLastTask(label: label)
        saveSettings()
    }

    func endLastTask(_ label: String) {
        settings.finishLastTask(label: label)
        saveSettings()
    }

    func notifyTaskFinished(state: TaskRunState) {
        guard settings.notifications else { return }
        if state == .succeeded {
            showToast(t("notification.build_done"))
        } else if state == .failed {
            showToast(t("notification.build_failed"))
        }
        if !NSApp.isActive {
            NSApp.requestUserAttention(.informationalRequest)
            NSSound.beep()
        }
    }
}
