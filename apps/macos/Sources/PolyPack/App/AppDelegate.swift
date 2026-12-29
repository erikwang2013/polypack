import AppKit

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    /// Quit guard: cancel confirmation when a build / verify / worker is running.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let app = AppModel.shared
        guard app.hasRunningTask() else { return .terminateNow }
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = app.t("notification.quit_confirm")
        alert.addButton(withTitle: app.t("common.cancel"))
        alert.addButton(withTitle: app.t("app.cancel_and_quit", zh: "取消并退出", en: "Cancel and Quit"))
        let response = alert.runModal()
        guard response == .alertSecondButtonReturn else { return .terminateCancel }
        app.cancelAllTasks()
        return .terminateNow
    }

    func applicationWillTerminate(_ notification: Notification) {
        let app = AppModel.shared
        saveWindowFrame(app)
        app.cancelAllTasks()
        app.tasks.flushLogFile()
    }

    /// Reopen main window when the Dock icon is clicked.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag {
            for window in sender.windows where window.canBecomeMain {
                window.makeKeyAndOrderFront(nil)
                break
            }
        }
        return true
    }

    /// Folder / config file dropped on the Dock icon.
    func application(_ application: NSApplication, open urls: [URL]) {
        guard let url = urls.first else { return }
        DispatchQueue.main.async {
            AppModel.shared.handleDropped(url)
        }
    }

    private func saveWindowFrame(_ app: AppModel) {
        let window = NSApp.windows.first { $0.isVisible && $0.styleMask.contains(.titled) && $0.contentView != nil }
        guard let window = window else { return }
        let size = window.contentView?.bounds.size ?? window.frame.size
        app.updateSettings { settings in
            settings.windowWidth = Int(size.width.rounded())
            settings.windowHeight = Int(size.height.rounded())
            settings.windowMaximized = window.isZoomed
        }
    }
}
