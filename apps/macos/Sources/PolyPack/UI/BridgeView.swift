import SwiftUI

struct BridgeView: View {
    @EnvironmentObject private var app: AppModel
    @State private var mode = 0
    @State private var configPath = ""
    @State private var genLangs: Set<String> = ["kotlin"]
    @State private var genDryRun = false
    @State private var genCache = false
    @State private var aarAbis: Set<String> = Set(BridgeArgs.defaultAarAbis)
    @State private var aarMinSdk = ""
    @State private var aarOut = ""
    @State private var aarKotlin = false
    @State private var aarProfile = "local"
    @State private var aarNoCache = false
    @State private var ohosAbis: Set<String> = Set(BridgeArgs.defaultOhosAbis)
    @State private var wasmOut = ""
    @State private var wasmProfile = "local"
    @State private var wasmNoCache = false
    @State private var errorText: String?

    private var recommendedConfig: String { app.project?.configPath.path ?? "" }

    var body: some View {
        PageScaffold(title: app.t("nav.bridge", zh: "桥接与绑定", en: "Bridge & Bindings")) {
            configCard
            modeCard
            RunnerPanel()
        }
        .onAppear {
            if configPath.isEmpty { configPath = recommendedConfig }
        }
    }

    private var configCard: some View {
        Card {
            SectionHeader(
                title: app.t("bridge.title", zh: "桥接代码生成", en: "Bridge code generation"),
                subtitle: app.t("bridge.subtitle", zh: "调用 CLI 的 bridge 子命令，生成 Kotlin / Swift / N-API 绑定、Android AAR、HarmonyOS 库或 Wasm 产物。", en: "Runs the CLI bridge subcommands to generate Kotlin / Swift / N-API bindings, an Android AAR, a HarmonyOS library, or Wasm output.")
            )
            FormField(app.t("bridge.config", zh: "工程配置路径", en: "Project config path")) {
                HStack(spacing: 8) {
                    TextField("polypack.toml", text: $configPath)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(.callout, design: .monospaced))
                        .frame(maxWidth: 420)
                    Button(app.t("common.choose_file", zh: "选择文件", en: "Choose file")) {
                        if let url = FileDialogs.chooseFile(title: "polypack.toml") { configPath = url.path }
                    }
                    .controlSize(.small)
                    if !recommendedConfig.isEmpty && configPath != recommendedConfig {
                        Button(app.t("bridge.use_project_config", zh: "使用当前工程", en: "Use project config")) {
                            configPath = recommendedConfig
                        }
                        .controlSize(.small)
                    }
                }
            }
            if let doctor = app.doctor {
                HStack(spacing: 6) {
                    Text(app.t("bridge.toolchain", zh: "工具链探测", en: "Toolchain probes")).font(.caption).foregroundStyle(.secondary)
                    StatusBadge(
                        text: app.t("bridge.probes_found", zh: "已找到 \(doctor.summary.found) 项", en: "\(doctor.summary.found) found"),
                        systemImage: "checkmark.circle.fill",
                        color: Brand.green
                    )
                    if doctor.missingCount > 0 {
                        StatusBadge(
                            text: app.t("bridge.probes_missing", zh: "缺少 \(doctor.missingCount) 项", en: "\(doctor.missingCount) missing"),
                            systemImage: "exclamationmark.triangle.fill",
                            color: Brand.amber
                        )
                    }
                    Button(app.t("bridge.open_doctor", zh: "查看环境体检", en: "Open environment check")) {
                        app.page = .toolbox
                    }
                    .buttonStyle(.link)
                    .font(.caption)
                }
            } else {
                Text(app.t("bridge.doctor_hint", zh: "尚未运行环境体检；缺少 kotlinc / NDK / Swift 等工具时生成会失败，可在工具箱中运行体检。", en: "No environment check has run yet; generation fails without kotlinc / NDK / Swift etc. Run the check in Toolbox."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var modeCard: some View {
        Card {
            Picker("", selection: $mode) {
                Text(app.t("bridge.mode_generate", zh: "生成绑定", en: "Generate bindings")).tag(0)
                Text(app.t("bridge.mode_aar", zh: "Android AAR", en: "Android AAR")).tag(1)
                Text(app.t("bridge.mode_ohos", zh: "HarmonyOS 桥接", en: "HarmonyOS bridge")).tag(2)
                Text("Wasm").tag(3)
            }
            .labelsHidden()
            .pickerStyle(.segmented)
            .frame(maxWidth: 560)
            Divider()
            switch mode {
            case 0: generateForm
            case 1: aarForm
            case 2: ohosForm
            default: wasmForm
            }
            if let error = errorText {
                Text(error).font(.caption).foregroundStyle(Brand.rose).fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                Button(runTitle) { runCurrent() }
                    .buttonStyle(.borderedProminent)
                    .disabled(app.runner.running)
                if app.tasks.isRunning && !app.runner.running {
                    Text(app.t("app.task_busy", zh: "有任务正在运行，请先等待或取消。", en: "A task is already running; wait or cancel it first."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
            }
        }
    }

    private var runTitle: String {
        switch mode {
        case 0: return "polypack bridge generate"
        case 1: return "polypack bridge aar"
        case 2: return "polypack bridge ohos"
        default: return "polypack bridge wasm"
        }
    }

    // MARK: - Forms

    @ViewBuilder
    private var generateForm: some View {
        FormField(app.t("bridge.languages", zh: "绑定语言", en: "Binding languages")) {
            HStack(spacing: 14) {
                ForEach(BridgeArgs.languages, id: \.self) { lang in
                    Toggle(lang, isOn: setBinding(lang, in: $genLangs))
                }
            }
        }
        HStack(spacing: 14) {
            Toggle(app.t("bridge.cache", zh: "复用缓存（--cache）", en: "Use cache (--cache)"), isOn: $genCache)
            Toggle(app.t("release.dry_run"), isOn: $genDryRun)
        }
    }

    @ViewBuilder
    private var aarForm: some View {
        FormField("ABI", hint: app.t("bridge.abi_hint", zh: "全部取消勾选时使用默认值：\(BridgeArgs.defaultAarAbis.joined(separator: ", "))。", en: "Leaving all unchecked uses defaults: \(BridgeArgs.defaultAarAbis.joined(separator: ", ")).")) {
            HStack(spacing: 14) {
                ForEach(BridgeArgs.androidAbis, id: \.self) { abi in
                    Toggle(abi, isOn: setBinding(abi, in: $aarAbis))
                }
            }
        }
        HStack(alignment: .top, spacing: 16) {
            FormField("minSdk", hint: "default \(BridgeArgs.defaultMinSdk)") { monoField($aarMinSdk, placeholder: String(BridgeArgs.defaultMinSdk)) }
            FormField(app.t("bridge.out", zh: "输出路径（可选）", en: "Output path (optional)")) {
                HStack(spacing: 6) {
                    monoField($aarOut)
                    Button(app.t("common.choose_folder")) {
                        if let url = FileDialogs.chooseFolder(title: "AAR output") { aarOut = url.path }
                    }
                    .controlSize(.small)
                }
            }
        }
        HStack(spacing: 14) {
            Toggle("--kotlin", isOn: $aarKotlin)
            Toggle("--no-cache", isOn: $aarNoCache)
            Picker(app.t("farm.profile", zh: "构建 profile", en: "Build profile"), selection: $aarProfile) {
                Text("local").tag("local")
                Text("ci").tag("ci")
            }
            .frame(maxWidth: 200)
        }
    }

    @ViewBuilder
    private var ohosForm: some View {
        FormField("ABI", hint: app.t("bridge.abi_hint", zh: "全部取消勾选时使用默认值：\(BridgeArgs.defaultOhosAbis.joined(separator: ", "))。", en: "Leaving all unchecked uses defaults: \(BridgeArgs.defaultOhosAbis.joined(separator: ", ")).")) {
            HStack(spacing: 14) {
                ForEach(BridgeArgs.ohosAbis, id: \.self) { abi in
                    Toggle(abi, isOn: setBinding(abi, in: $ohosAbis))
                }
            }
        }
        Text(app.t("bridge.ohos_note", zh: "HarmonyOS 桥接需要 OHOS NDK / SDK 与签名配置；工具缺失时请先设置工具路径覆盖并运行环境体检。", en: "The HarmonyOS bridge needs the OHOS NDK / SDK and signing config; when tools are missing, set tool path overrides and run the environment check first."))
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder
    private var wasmForm: some View {
        HStack(alignment: .top, spacing: 16) {
            FormField(app.t("bridge.wasm_out", zh: "输出目录（可选）", en: "Output directory (optional)")) {
                HStack(spacing: 6) {
                    monoField($wasmOut)
                    Button(app.t("common.choose_folder")) {
                        if let url = FileDialogs.chooseFolder(title: "Wasm output") { wasmOut = url.path }
                    }
                    .controlSize(.small)
                }
            }
        }
        HStack(spacing: 14) {
            Toggle("--no-cache", isOn: $wasmNoCache)
            Picker(app.t("farm.profile", zh: "构建 profile", en: "Build profile"), selection: $wasmProfile) {
                Text("local").tag("local")
                Text("ci").tag("ci")
            }
            .frame(maxWidth: 200)
        }
    }

    // MARK: - Helpers

    private func monoField(_ text: Binding<String>, placeholder: String = "") -> some View {
        TextField(placeholder, text: text)
            .textFieldStyle(.roundedBorder)
            .font(.system(.callout, design: .monospaced))
            .frame(maxWidth: 300)
    }

    private func setBinding(_ value: String, in set: Binding<Set<String>>) -> Binding<Bool> {
        Binding(
            get: { set.wrappedValue.contains(value) },
            set: { on in
                if on { set.wrappedValue.insert(value) } else { set.wrappedValue.remove(value) }
            }
        )
    }

    // MARK: - Actions

    private func runCurrent() {
        errorText = nil
        do {
            let args: [String]
            switch mode {
            case 0:
                args = try BridgeArgs.generateArgs(
                    config: configPath,
                    langs: BridgeArgs.languages.filter { genLangs.contains($0) },
                    dryRun: genDryRun,
                    cache: genCache
                )
            case 1:
                args = try BridgeArgs.aarArgs(BridgeArgs.AarInput(
                    config: configPath,
                    abis: BridgeArgs.androidAbis.filter { aarAbis.contains($0) },
                    minSdk: aarMinSdk,
                    out: aarOut,
                    kotlin: aarKotlin,
                    profile: aarProfile,
                    noCache: aarNoCache
                ))
            case 2:
                args = try BridgeArgs.ohosArgs(config: configPath, abis: BridgeArgs.ohosAbis.filter { ohosAbis.contains($0) })
            default:
                args = try BridgeArgs.wasmArgs(BridgeArgs.WasmInput(
                    config: configPath,
                    out: wasmOut,
                    profile: wasmProfile,
                    noCache: wasmNoCache
                ))
            }
            app.runCommand(title: runTitle, args: args, cwd: app.project?.root)
        } catch let error as ServiceError {
            errorText = error.text(lang: app.lang)
        } catch {
            errorText = error.localizedDescription
        }
    }
}
