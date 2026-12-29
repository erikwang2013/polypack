//! 骨架工程脚本生成（Stage 描述、SDK 版本、AppScope / module 清单、构建配置）。

use super::*;

/// 两态工程落点与产物命名（`plan()` 与 `package()` 共用的纯路径推导，不写盘）。
pub(crate) struct Stage {
    /// `<工程根>/harmony/`（两态的工程目录；out_dir 之外）。
    pub(crate) project: PathBuf,
    /// 骨架生成态（`false` = 复用既有工程）。
    pub(crate) skeleton: bool,
    /// 产物基名 `<kebab>-<version>`。
    pub(crate) base: String,
    /// 生效的 `versionCode`（显式值优先，否则由语义化版本派生，与 Android 同口径）。
    pub(crate) version_code: u32,
    /// 生效的 `versionName`（产品语义化版本）。
    pub(crate) version_name: String,
    /// `build-profile.json5` 的 `compatibleSdkVersion`（`5.1.1(19)` 形态）。
    pub(crate) compatible_sdk: String,
    /// `oh-package.json5` / `hvigor-config.json5` 的 `modelVersion`（平台段 `5.1.1`）。
    pub(crate) model_version: String,
}

/// 推导工程落点（只读目录状态）：`<工程根>/harmony/` 含标志文件 → 复用；
/// 工程根自身含标志文件 → 复用（host 直接指到工程）；否则骨架生成到 `<工程根>/harmony/`。
pub(crate) fn stage(inputs: &BundleInputs, harmony: &HarmonyInputs, tools: &HarmonyTools) -> Stage {
    // 缺省工程根 = out_dir（库调用方未给宿主根时，骨架落 `out_dir/harmony`；CLI 恒给工程根）。
    let host = harmony
        .host_project
        .clone()
        .unwrap_or_else(|| inputs.out_dir.clone());
    let nested = host.join("harmony");
    let (project, skeleton) = if nested.join(PROJECT_MARKER).is_file() {
        (nested, false)
    } else if host.join(PROJECT_MARKER).is_file() {
        (host, false)
    } else {
        (nested, true)
    };
    let (sdk_platform, sdk_api) = sdk_versions(&tools.hvigorw);
    Stage {
        base: format!("{}-{}", inputs.product.kebab_name(), inputs.product.version),
        version_code: derive_version_code(&inputs.product.version, harmony.version_code),
        version_name: inputs.product.version.clone(),
        compatible_sdk: format!("{sdk_platform}({sdk_api})"),
        model_version: sdk_platform,
        project,
        skeleton,
    }
}

/// SDK 版本：由 hvigorw 路径回溯 command-line-tools 根读 `sdk/default/sdk-pkg.json`
/// 的 `platformVersion` / `apiVersion`；读不到 → 内置缺省（见常量）。
pub(crate) fn sdk_versions(hvigorw: &Path) -> (String, String) {
    let pkg = hvigorw
        .parent()
        .and_then(Path::parent)
        .map(|root| root.join("sdk/default/sdk-pkg.json"))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let get = |key: &str| {
        pkg.as_ref()
            .and_then(|value| value.pointer(&format!("/data/{key}")))
            .and_then(|value| value.as_str())
            .map(str::to_string)
    };
    (
        get("platformVersion").unwrap_or_else(|| DEFAULT_SDK_PLATFORM.to_string()),
        get("apiVersion").unwrap_or_else(|| DEFAULT_SDK_API.to_string()),
    )
}

/// 两态共用的元数据脚本：`AppScope/app.json5`（产品元数据）与 `AppScope` 应用名字符串。
pub(crate) fn metadata_scripts(inputs: &BundleInputs, stage: &Stage) -> Vec<ScriptFile> {
    vec![
        ScriptFile {
            path: stage.project.join("AppScope/app.json5"),
            contents: app_json(&inputs.product, stage),
        },
        ScriptFile {
            path: stage
                .project
                .join("AppScope/resources/base/element/string.json"),
            contents: app_name_json(&inputs.product),
        },
    ]
}

/// `AppScope/app.json5`：产品元数据进入 HAP 清单（`module.json` 的 `app` 段由此而来）。
pub(crate) fn app_json(product: &ProductInfo, stage: &Stage) -> String {
    format!(
        "{{\n  \"app\": {{\n    \"bundleName\": \"{}\",\n    \"vendor\": \"{}\",\n    \
         \"versionCode\": {},\n    \"versionName\": \"{}\",\n    \"icon\": \"$media:app_icon\",\n    \
         \"label\": \"$string:app_name\"\n  }}\n}}\n",
        bundle_name(&product.identifier),
        product.manufacturer,
        stage.version_code,
        stage.version_name,
    )
}

/// `AppScope` 的 `app_name` 字符串（HAP label 引用 `$string:app_name`）。
pub(crate) fn app_name_json(product: &ProductInfo) -> String {
    format!(
        "{{\n  \"string\": [\n    {{ \"name\": \"app_name\", \"value\": \"{}\" }}\n  ]\n}}\n",
        product.name
    )
}

/// bundleName 折叠：HarmonyOS 只允许 `[a-zA-Z0-9_]` 段（`-` 等非法），逐段保留合法字符、
/// 其余 → `_`（标识符来自 `polypack init` 的 `com.polypack.<kebab>` 约定，连字符是常态）。
///
/// shortcut: 数字开头的段补 `_` 前缀（与 Android 折叠同款）；HarmonyOS 规范要求段首为字母，
/// 该形态真实项目未见，出现时构建器会明确报错——到那次再加字母前缀折叠。
pub(crate) fn bundle_name(identifier: &str) -> String {
    identifier
        .split('.')
        .map(|segment| {
            let mut mapped = String::with_capacity(segment.len() + 1);
            for (index, ch) in segment.char_indices() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    if index == 0 && ch.is_ascii_digit() {
                        mapped.push('_');
                    }
                    mapped.push(ch);
                } else {
                    mapped.push('_');
                }
            }
            mapped
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// 骨架工程的静态文件（配置 + 占位页；图标 PNG 与产品名内插由 `package()` / 参数补）。
///
/// TV 目标（`harmonyos-tv`）只改 `module.json5` 的 `deviceTypes`（T-M4-14：TV 分发 /
/// 安装要求含 `tv`）；复用既有 RNOH 宿主工程时该字段已由宿主模板给出，不改写。
pub(crate) fn skeleton_scripts(
    inputs: &BundleInputs,
    stage: &Stage,
    spec: &TargetSpec,
) -> Vec<ScriptFile> {
    let project = &stage.project;
    let name = &inputs.product.name;
    let scripts: Vec<(&str, String)> = vec![
        (
            "build-profile.json5",
            format!(
                "{{\n  \"app\": {{\n    \"signingConfigs\": [],\n    \"products\": [\n      {{\n        \
                 \"name\": \"default\",\n        \"signingConfig\": \"default\",\n        \
                 \"compatibleSdkVersion\": \"{}\",\n        \"runtimeOS\": \"HarmonyOS\"\n      }}\n    ],\n    \
                 \"buildModeSet\": [\n      {{ \"name\": \"debug\" }},\n      {{ \"name\": \"release\" }}\n    ]\n  }},\n  \
                 \"modules\": [\n    {{\n      \"name\": \"entry\",\n      \"srcPath\": \"./entry\",\n      \
                 \"targets\": [\n        {{ \"name\": \"default\", \"applyToProducts\": [\"default\"] }}\n      ]\n    }}\n  ]\n}}\n",
                stage.compatible_sdk,
            ),
        ),
        (
            "hvigorfile.ts",
            "import { appTasks } from '@ohos/hvigor-ohos-plugin';\n\nexport default {\n  system: appTasks,\n  plugins: []\n}\n".to_string(),
        ),
        (
            "oh-package.json5",
            format!(
                "{{\n  \"modelVersion\": \"{}\",\n  \"description\": \"{}\",\n  \"dependencies\": {{}},\n  \"devDependencies\": {{}}\n}}\n",
                stage.model_version, name,
            ),
        ),
        (
            "hvigor/hvigor-config.json5",
            format!(
                "{{\n  \"modelVersion\": \"{}\",\n  \"dependencies\": {{}},\n  \"execution\": {{}},\n  \
                 \"logging\": {{ \"level\": \"info\" }},\n  \"debugging\": {{ \"stacktrace\": false }},\n  \
                 \"nodeOptions\": {{ \"maxOldSpaceSize\": 8192 }}\n}}\n",
                stage.model_version,
            ),
        ),
        (
            "entry/build-profile.json5",
            "{\n  \"apiType\": \"stageMode\",\n  \"buildOption\": {},\n  \"targets\": [\n    { \"name\": \"default\" }\n  ]\n}\n".to_string(),
        ),
        (
            "entry/hvigorfile.ts",
            "import { hapTasks } from '@ohos/hvigor-ohos-plugin';\n\nexport default {\n  system: hapTasks,\n  plugins: []\n}\n".to_string(),
        ),
        (
            "entry/oh-package.json5",
            "{\n  \"name\": \"entry\",\n  \"version\": \"1.0.0\",\n  \"description\": \"entry module\",\n  \"main\": \"\",\n  \"author\": \"\",\n  \"license\": \"\",\n  \"dependencies\": {}\n}\n".to_string(),
        ),
        (
            "entry/src/main/module.json5",
            "{\n  \"module\": {\n    \"name\": \"entry\",\n    \"type\": \"entry\",\n    \"description\": \"$string:module_desc\",\n    \"mainElement\": \"EntryAbility\",\n    \"deviceTypes\": [\"default\", \"tablet\"],\n    \"deliveryWithInstall\": true,\n    \"installationFree\": false,\n    \"pages\": \"$profile:main_pages\",\n    \"abilities\": [\n      {\n        \"name\": \"EntryAbility\",\n        \"srcEntry\": \"./ets/entryability/EntryAbility.ets\",\n        \"description\": \"$string:EntryAbility_desc\",\n        \"icon\": \"$media:icon\",\n        \"label\": \"$string:EntryAbility_label\",\n        \"startWindowIcon\": \"$media:icon\",\n        \"startWindowBackground\": \"$color:start_window_background\",\n        \"exported\": true,\n        \"skills\": [\n          { \"entities\": [\"entity.system.home\"], \"actions\": [\"action.system.home\"] }\n        ]\n      }\n    ]\n  }\n}\n".to_string(),
        ),
        (
            "entry/src/main/ets/entryability/EntryAbility.ets",
            "import { AbilityConstant, UIAbility, Want } from '@kit.AbilityKit';\nimport { window } from '@kit.ArkUI';\n\nexport default class EntryAbility extends UIAbility {\n  onCreate(want: Want, launchParam: AbilityConstant.LaunchParam): void {\n    // 宿主桥接与业务装载由 T-M3-01 的 RNOH 模板接管；骨架只作可运行占位。\n  }\n\n  onWindowStageCreate(windowStage: window.WindowStage): void {\n    windowStage.loadContent('pages/Index');\n  }\n}\n".to_string(),
        ),
        (
            "entry/src/main/ets/pages/Index.ets",
            format!(
                "@Entry\n@Component\nstruct Index {{\n  @State message: string = '{name}';\n\n  build() {{\n    Column() {{\n      Text(this.message)\n        .fontSize(24)\n        .fontWeight(FontWeight.Bold)\n    }}\n    .width('100%')\n    .height('100%')\n    .justifyContent(FlexAlign.Center)\n  }}\n}}\n"
            ),
        ),
        (
            "entry/src/main/resources/base/element/string.json",
            format!(
                "{{\n  \"string\": [\n    {{ \"name\": \"module_desc\", \"value\": \"{name} entry module\" }},\n    \
                 {{ \"name\": \"EntryAbility_desc\", \"value\": \"{name}\" }},\n    \
                 {{ \"name\": \"EntryAbility_label\", \"value\": \"{name}\" }}\n  ]\n}}\n"
            ),
        ),
        (
            "entry/src/main/resources/base/element/color.json",
            "{\n  \"color\": [\n    { \"name\": \"start_window_background\", \"value\": \"#FFFFFF\" }\n  ]\n}\n".to_string(),
        ),
        (
            "entry/src/main/resources/base/profile/main_pages.json",
            "{\n  \"src\": [\n    \"pages/Index\"\n  ]\n}\n".to_string(),
        ),
    ];
    let tv = spec.id == "harmonyos-tv";
    scripts
        .into_iter()
        .map(|(relative, mut contents)| {
            if tv && relative == "entry/src/main/module.json5" {
                contents = contents.replace(
                    "\"deviceTypes\": [\"default\", \"tablet\"]",
                    "\"deviceTypes\": [\"default\", \"tv\"]",
                );
            }
            ScriptFile {
                path: project.join(relative),
                contents,
            }
        })
        .collect()
}
