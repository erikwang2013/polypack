import SwiftUI
import AppKit

/// Native macOS menu bar: File / Edit / View / Build / Window / Help plus
/// shortcuts ⌘N ⌘O ⌘, ⌘Q ⌘B ⌘K and ⌘1…⌘9.
struct MenuCommands: Commands {
    @ObservedObject var app: AppModel

    var body: some Commands {
        CommandGroup(replacing: .appInfo) {
            Button(app.t("app.about", zh: "关于 PolyPack", en: "About PolyPack")) {
                app.showAboutSheet = true
            }
        }
        CommandGroup(replacing: .appSettings) {
            Button(app.t("settings.title")) { app.page = .settings }
                .keyboardShortcut(",", modifiers: .command)
        }
        CommandGroup(replacing: .appTermination) {
            Button(app.t("app.quit", zh: "退出 PolyPack", en: "Quit PolyPack")) {
                NSApp.terminate(nil)
            }
            .keyboardShortcut("q", modifiers: .command)
        }
        CommandGroup(replacing: .newItem) {
            Button(app.t("new_project.create")) { app.showNewProjectSheet = true }
                .keyboardShortcut("n", modifiers: .command)
            Button(app.t("header.open_project")) { app.openProjectPanel() }
                .keyboardShortcut("o", modifiers: .command)
            Button(app.t("header.open_config_file")) { app.openConfigPanel() }
            Divider()
            Button(app.t("app.command_palette", zh: "命令面板", en: "Command Palette")) {
                app.showCommandPalette = true
            }
            .keyboardShortcut("k", modifiers: .command)
        }
        CommandMenu(app.t("build.title")) {
            Button(app.t("build.title")) {
                if app.canStartBuild {
                    app.startBuild()
                } else {
                    app.page = .build
                }
            }
            .keyboardShortcut("b", modifiers: .command)
            Button(app.t("verify.title")) { app.page = .verify }
            Button(app.t("build.resign")) { app.page = .signing }
            Divider()
            Button(app.t("nav.targets")) { app.page = .targets }
            Button(app.t("nav.toolbox")) { app.page = .toolbox }
        }
        CommandMenu(app.t("app.menu_view", zh: "显示", en: "View")) {
            Button(app.t("nav.home")) { app.page = .home }
                .keyboardShortcut("1", modifiers: .command)
            Button(app.t("nav.project")) { app.page = .project }
                .keyboardShortcut("2", modifiers: .command)
            Button(app.t("nav.build")) { app.page = .build }
                .keyboardShortcut("3", modifiers: .command)
            Button(app.t("nav.verify")) { app.page = .verify }
                .keyboardShortcut("4", modifiers: .command)
            Button(app.t("nav.targets")) { app.page = .targets }
                .keyboardShortcut("5", modifiers: .command)
            Button(app.t("nav.history")) { app.page = .history }
                .keyboardShortcut("6", modifiers: .command)
            Button(app.t("nav.signing")) { app.page = .signing }
                .keyboardShortcut("7", modifiers: .command)
            Button(app.t("nav.publish")) { app.page = .publish }
                .keyboardShortcut("8", modifiers: .command)
            Button(app.t("nav.settings")) { app.page = .settings }
                .keyboardShortcut("9", modifiers: .command)
        }
        CommandGroup(replacing: .help) {
            Button(Docs.links[0].label(lang: app.lang)) { app.openURL(Docs.links[0].url) }
            Button(Docs.links[1].label(lang: app.lang)) { app.openURL(Docs.links[1].url) }
            Button(Docs.links[2].label(lang: app.lang)) { app.openURL(Docs.links[2].url) }
            Button(Docs.links[3].label(lang: app.lang)) { app.openURL(Docs.links[3].url) }
            Button(Docs.links[4].label(lang: app.lang)) { app.openURL(Docs.links[4].url) }
            Button(Docs.links[5].label(lang: app.lang)) { app.openURL(Docs.links[5].url) }
            Divider()
            Button(app.t("help.shortcuts")) { app.showShortcutsSheet = true }
            Button(app.t("help.open_logs")) { app.openLogFolder() }
            Button(app.t("settings.export_diagnostics")) { exportDiagnostics() }
        }
    }

    private func exportDiagnostics() {
        if let url = FileDialogs.saveFile(title: app.t("settings.export_diagnostics"), defaultName: "polypack-diagnostics.txt") {
            app.exportDiagnostics(to: url)
        }
    }
}
