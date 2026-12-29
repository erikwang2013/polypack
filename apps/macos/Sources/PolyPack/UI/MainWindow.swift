import SwiftUI
import AppKit
import UniformTypeIdentifiers

struct MainWindow: View {
    @EnvironmentObject private var app: AppModel
    @EnvironmentObject private var tasks: TaskCenter
    @State private var dropTargeted = false

    private var colorScheme: ColorScheme? {
        switch app.settings.theme {
        case "light": return .light
        case "dark": return .dark
        default: return nil
        }
    }

    var body: some View {
        Group {
            if app.settings.onboardingDone {
                chrome
            } else {
                OnboardingView()
            }
        }
        .frame(minWidth: CGFloat(Settings.minWindowWidth), minHeight: CGFloat(Settings.minWindowHeight))
        .preferredColorScheme(colorScheme)
        .overlay(alignment: .top) { toastOverlay }
        .overlay { if dropTargeted { dropOverlay } }
        .sheet(isPresented: $app.showNewProjectSheet) {
            NewProjectSheet()
                .environmentObject(app)
        }
        .sheet(isPresented: $app.showShortcutsSheet) {
            ShortcutsView()
                .environmentObject(app)
        }
        .sheet(isPresented: $app.showAboutSheet) {
            AboutSheet()
                .environmentObject(app)
        }
        .sheet(isPresented: $app.showCommandPalette) {
            CommandPaletteView()
                .environmentObject(app)
        }
        .background(WindowConfigurator { window in configure(window) })
        .onDrop(of: [UTType.fileURL.identifier], isTargeted: $dropTargeted) { providers in
            handleDrop(providers)
        }
    }

    private var chrome: some View {
        NavigationSplitView {
            SidebarView()
                .navigationSplitViewColumnWidth(min: 190, ideal: 215, max: 260)
        } detail: {
            VStack(spacing: 0) {
                HeaderBar()
                Divider()
                detailContent
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                Divider()
                TaskDock()
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    @ViewBuilder
    private var detailContent: some View {
        switch app.page {
        case .home: HomeView()
        case .project: ProjectView()
        case .build: BuildView()
        case .verify: VerifyView()
        case .bridge: BridgeView()
        case .signing: SigningView()
        case .publish: PublishView()
        case .release: ReleaseView()
        case .deploy: DeployView()
        case .plugins: PluginsView()
        case .targets: TargetsView()
        case .farm: FarmView()
        case .toolbox: ToolboxView()
        case .history: HistoryView()
        case .settings: SettingsView()
        }
    }

    @ViewBuilder
    private var toastOverlay: some View {
        if let toast = app.toast {
            Text(toast)
                .font(.callout)
                .padding(.horizontal, 14)
                .padding(.vertical, 8)
                .background(.regularMaterial, in: Capsule())
                .overlay(Capsule().stroke(Color(nsColor: .separatorColor).opacity(0.6), lineWidth: 1))
                .shadow(radius: 6, y: 2)
                .padding(.top, 14)
                .transition(.move(edge: .top).combined(with: .opacity))
        }
    }

    private var dropOverlay: some View {
        RoundedRectangle(cornerRadius: 12)
            .stroke(Brand.cyan, style: StrokeStyle(lineWidth: 3, dash: [8]))
            .padding(8)
            .allowsHitTesting(false)
    }

    private func configure(_ window: NSWindow) {
        window.title = AppInfo.name
        window.minSize = NSSize(width: CGFloat(Settings.minWindowWidth), height: CGFloat(Settings.minWindowHeight))
        window.tabbingMode = .disallowed
        guard !app.windowConfigured else { return }
        app.windowConfigured = true
        let width = CGFloat(min(max(app.settings.windowWidth, Settings.minWindowWidth), 4000))
        let height = CGFloat(min(max(app.settings.windowHeight, Settings.minWindowHeight), 3000))
        window.setContentSize(NSSize(width: width, height: height))
        window.center()
        if app.settings.windowMaximized {
            window.zoom(nil)
        }
    }

    private func handleDrop(_ providers: [NSItemProvider]) -> Bool {
        guard let provider = providers.first else { return false }
        _ = provider.loadObject(ofClass: URL.self) { url, _ in
            guard let url = url else { return }
            DispatchQueue.main.async {
                app.handleDropped(url)
            }
        }
        return true
    }
}
