//! 归档条目组装、dex 处理、版本号派生与校验小工具。

use super::*;

/// 入选原生库的 ABI：显式 `abi_filters` 优先；否则取 `native_libs` 出现的 ABI，
/// 固定顺序 arm64-v8a → armeabi-v7a → x86_64 → x86（表外 ABI 按字典序在后）。
pub(crate) fn selected_abis(android: &AndroidInputs) -> Vec<String> {
    if !android.abi_filters.is_empty() {
        return android.abi_filters.clone();
    }
    let mut present: Vec<String> = android
        .native_libs
        .iter()
        .map(|lib| lib.abi.clone())
        .collect();
    present.sort();
    present.dedup();
    present.sort_by_key(|abi| {
        ABI_ORDER
            .iter()
            .position(|known| known == &abi.as_str())
            .unwrap_or(ABI_ORDER.len())
    });
    present
}

/// `lib/<abi>/<文件名>` 条目（APK 与 AAB 模块同布局）。
pub(crate) fn lib_entries(android: &AndroidInputs) -> Result<Vec<(String, PathBuf)>, BundleError> {
    let abis = selected_abis(android);
    let mut entries = Vec::new();
    for lib in &android.native_libs {
        // ABI 目录名进产物路径：只允许 [a-z0-9_-]（防路径穿越进 APK / AAB）。
        if lib.abi.is_empty()
            || !lib
                .abi
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
        {
            return Err(BundleError::InvalidInput {
                packager: ANDROID,
                field: "android.native_libs",
                value: lib.abi.clone(),
                reason: "ABI 目录名只允许 [a-z0-9_-]（如 arm64-v8a）".to_string(),
            });
        }
        if abis.contains(&lib.abi) {
            entries.push((
                format!(
                    "lib/{}/{}",
                    lib.abi,
                    file_name(&lib.path, "android.native_libs")?
                ),
                lib.path.clone(),
            ));
        }
    }
    Ok(entries)
}

/// `assets/` 条目：显式 `assets` 目录优先，缺省用 UI 产物（RN bundle 等）。
pub(crate) fn asset_entries(
    inputs: &BundleInputs,
    android: &AndroidInputs,
) -> Result<Vec<(String, PathBuf)>, BundleError> {
    let Some(root) = android.assets.as_deref().or(inputs.ui_dist.as_deref()) else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    collect_tree(root, "assets", &mut entries)?;
    Ok(entries)
}

/// 递归收集目录树为 `前缀/相对路径` 条目（符号链接不入包：assets 由构建产出，无链接语义）。
pub(crate) fn collect_tree(
    root: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), BundleError> {
    for entry in std::fs::read_dir(root).map_err(io_err(root))? {
        let entry = entry.map_err(io_err(root))?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(io_err(&path))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if file_type.is_dir() {
            collect_tree(&path, &format!("{prefix}/{name}"), out)?;
        } else if file_type.is_file() {
            out.push((format!("{prefix}/{name}"), path));
        }
    }
    Ok(())
}

/// dex 条目：`*.dex` 直接入包；`*.jar` 交给 d8 转 `classes.dex`（d8 缺失即 ToolMissing）。
pub(crate) fn dex_entries(
    android: &AndroidInputs,
    stage: &Stage,
    tools: &AndroidTools,
) -> Result<Vec<(String, PathBuf)>, BundleError> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    let mut jars: Vec<&Path> = Vec::new();
    for input in &android.dex_inputs {
        if is_dex(input) {
            entries.push((file_name(input, "android.dex_inputs")?, input.clone()));
        } else {
            jars.push(input);
        }
    }
    if !jars.is_empty() {
        let d8 = tools.d8.as_deref().ok_or_else(missing_d8)?;
        std::fs::create_dir_all(&stage.dex_dir).map_err(io_err(&stage.dex_dir))?;
        let mut args = vec![
            "--min-api".to_string(),
            android.min_sdk.to_string(),
            "--lib".to_string(),
            path_arg(&tools.android_jar),
            "--output".to_string(),
            path_arg(&stage.dex_dir),
        ];
        args.extend(jars.iter().map(|jar| path_arg(jar)));
        if let Err(err) = exec::run(&with_source_date(Command::new(path_arg(d8), args))) {
            // d8 由 java 驱动，老 JDK（< 17）的失败表现是 java 类加载栈（sun.misc.Launcher…），
            // 用户读不出修复动作：探测 `java -version`，把「需要 JDK 17+」作为修复提示
            // （`hint`，经 polypack-cli 接到 Diagnostic）。探测不到（无 java / 输出不可解析）不遮蔽原错误。
            let java = path_arg(tools.java.as_deref().unwrap_or(Path::new("java")));
            let version = exec::run(&Command::new(java, ["-version"]))
                .map(|out| String::from_utf8_lossy(&out.stderr).into_owned());
            return Err(match version.ok().and_then(|v| old_jdk_hint(&v)) {
                Some(hint) => err.with_hint(hint),
                None => err,
            });
        }
        for entry in std::fs::read_dir(&stage.dex_dir).map_err(io_err(&stage.dex_dir))? {
            let path = entry.map_err(io_err(&stage.dex_dir))?.path();
            if is_dex(&path) {
                entries.push((file_name(&path, "android.dex_inputs")?, path));
            }
        }
    }
    // 同名 dex（如两个 classes.dex）会让产物出现重复条目 → 明确拒绝，不静默丢件。
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    if entries.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(BundleError::InvalidInput {
            packager: ANDROID,
            field: "android.dex_inputs",
            value: entries
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            reason: "dex 条目重名（APK 内多 dex 须为 classes.dex / classes2.dex …）".to_string(),
        });
    }
    Ok(entries)
}

/// `java -version`（stderr）里的主版本 < 17 → 修复提示，否则 `None`。
///
/// 文件名后缀随平台（windows 上 java.exe——类加载栈同样出在老 JDK 上）；老式 `1.x` 命名
/// （`"1.8.0_402"` → 8）与 JEP 223（`"17.0.10"` → 17）都认。
pub(crate) fn old_jdk_hint(version_output: &str) -> Option<String> {
    let (_, rest) = version_output.split_once('"')?;
    let (version, _) = rest.split_once('"')?;
    let mut parts = version.split(['.', '_', '-']);
    let first = parts.next()?;
    let major: u32 = if first == "1" {
        parts.next()?.parse().ok()?
    } else {
        first.parse().ok()?
    };
    (major < 17).then(|| {
        format!(
            "检测到 JDK {major}（Android 构建链需要 JDK 17+）：d8 由 java 驱动，\
             老 JDK 在类加载阶段就失败。安装 / 切换 JDK 17+（如 Temurin 17）后重试"
        )
    })
}

/// （zip 内路径, 源文件）对。
pub(crate) type Entry = (String, PathBuf);

/// APK 与 AAB 模块的追加条目（dex 在 APK 根、模块在 `dex/` 下；原生库与 assets 同布局）。
pub(crate) fn added_entries(
    inputs: &BundleInputs,
    android: &AndroidInputs,
    dex: &[Entry],
) -> Result<(Vec<Entry>, Vec<Entry>), BundleError> {
    let libs = lib_entries(android)?;
    let assets = asset_entries(inputs, android)?;
    let mut apk: Vec<(String, PathBuf)> = dex.to_vec();
    apk.extend(libs.iter().cloned());
    apk.extend(assets.iter().cloned());
    let mut module: Vec<(String, PathBuf)> = dex
        .iter()
        .map(|(name, path)| (format!("dex/{name}"), path.clone()))
        .collect();
    module.extend(libs);
    module.extend(assets);
    Ok((apk, module))
}

/// AAB 模块 zip：proto APK 的清单移到 `manifest/`、丢 `META-INF`，再补 dex / lib / assets。
pub(crate) fn build_module(stage: &Stage, added: &[(String, PathBuf)]) -> Result<(), BundleError> {
    zipwrite::extend_zip(
        &stage.proto,
        &[("AndroidManifest.xml", MODULE_MANIFEST)],
        &["META-INF/"],
        added,
        &stage.module,
    )
}

/// APK 结构断言（notes 即事件流）：zip 条目清单 + `aapt2 dump badging` 的清单 / ABI / 语言行。
pub(crate) fn apk_notes(apk: &Path, tools: &AndroidTools) -> Vec<String> {
    let mut notes = Vec::new();
    match zipwrite::entry_names(apk) {
        Ok(names) => notes.push(format!("APK 结构：{}", names.join(", "))),
        Err(err) => notes.push(format!("APK 结构读取失败：{err}")),
    }
    let dump = Command::new(
        path_arg(&tools.aapt2),
        ["dump".to_string(), "badging".to_string(), path_arg(apk)],
    );
    if let Ok(output) = exec::run(&dump) {
        let text = String::from_utf8_lossy(&output.stdout);
        for key in ["package:", "native-code:", "locales:"] {
            if let Some(line) = text.lines().find(|line| line.starts_with(key)) {
                notes.push(format!("aapt2 dump badging：{line}"));
            }
        }
    }
    notes
}

/// `versionCode` 派生：`主*10000 + 次*100 + 补`（如 `1.2.3` → 10203），显式值优先。
pub fn derive_version_code(version: &str, explicit: Option<u32>) -> u32 {
    if let Some(code) = explicit {
        return code;
    }
    let (major, minor, patch) = crate::inputs::version_parts(version);
    // Google Play 的 versionCode 上限 2_100_000_000（越界的语义化版本夹取到上限）。
    u32::try_from(major * 10_000 + minor * 100 + patch)
        .unwrap_or(2_100_000_000)
        .min(2_100_000_000)
}

/// 生效的 `targetSdkVersion`（`0` → SDK 内最新平台）。
pub(crate) fn target_sdk(android: &AndroidInputs, tools: &AndroidTools) -> u32 {
    if android.target_sdk != 0 {
        return android.target_sdk;
    }
    tools.platform_api
}

/// 打包格式与打包器声明必须一致（防「按 apk 目标产出 aab」）。
pub(crate) fn check_format(spec: &TargetSpec, want: &str) -> Result<(), BundleError> {
    if spec.package.format == want {
        return Ok(());
    }
    Err(BundleError::InvalidInput {
        packager: ANDROID,
        field: "spec.package.format",
        value: spec.package.format.clone(),
        reason: format!("打包器要求格式 `{want}`（polypack.toml 的 [targets.*].package.format）"),
    })
}

/// Android 打包输入（`None` → 按产品元数据 + 图标 + UI 产物派生）。
pub(crate) fn android_inputs(inputs: &BundleInputs) -> AndroidInputs {
    inputs.android.clone().unwrap_or_default()
}

/// 口径生效的 Android 输入：Wear 变体把 minSdkVersion 抬到 [`WEAR_MIN_API`] 下限。
pub(crate) fn android_for(inputs: &BundleInputs, flavor: Flavor) -> AndroidInputs {
    let mut android = android_inputs(inputs);
    if flavor.wear {
        android.min_sdk = android.min_sdk.max(WEAR_MIN_API);
    }
    android
}

/// 是否有 `.jar` 输入（d8 只在此时必需）。
pub(crate) fn requires_d8(android: &AndroidInputs) -> bool {
    android.dex_inputs.iter().any(|input| !is_dex(input))
}

/// 扩展名是否为 `.dex`。
pub(crate) fn is_dex(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dex"))
}

/// 缺 d8 时的错误（`.jar` 必须经 d8 才能变 dex）。
pub(crate) fn missing_d8() -> BundleError {
    BundleError::ToolMissing {
        packager: ANDROID,
        tool: "d8".to_string(),
        hint: "Android SDK build-tools 自带 d8（`.jar` → `classes.dex`）；也可直接提供 `.dex` 输入"
            .to_string(),
    }
}

/// 条目用的文件名（入参路径必须带文件名）。
pub(crate) fn file_name(path: &Path, field: &'static str) -> Result<String, BundleError> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| BundleError::InvalidInput {
            packager: ANDROID,
            field,
            value: path.display().to_string(),
            reason: "路径缺少文件名".to_string(),
        })
}

/// 参数形态（路径一律显式传参，避免拼接成 shell 串）。
pub(crate) fn path_arg(path: &Path) -> String {
    path.display().to_string()
}
