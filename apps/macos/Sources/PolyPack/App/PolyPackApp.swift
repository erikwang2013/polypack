import SwiftUI

@main
struct PolyPackApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @StateObject private var app = AppModel.shared

    var body: some Scene {
        WindowGroup {
            MainWindow()
                .environmentObject(app)
                .environmentObject(app.tasks)
                .task { app.onLaunch() }
        }
        .defaultSize(width: CGFloat(Settings.defaultWindowWidth), height: CGFloat(Settings.defaultWindowHeight))
        .windowResizability(.contentMinSize)
        .commands {
            MenuCommands(app: app)
        }
    }
}
