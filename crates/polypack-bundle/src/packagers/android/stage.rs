//! AAPT2 / bundletool 命令组装与暂存目录。

use super::*;

/// 暂存目录内的全部落点（`plan()` 与 `package()` 共用的纯路径推导，不写盘）。
pub(crate) struct Stage {
    pub(crate) root: PathBuf,
    /// `aapt2 link --manifest` 实际使用的清单（生成件在暂存目录内，输入件在调用方给的路径）。
    pub(crate) manifest: PathBuf,
    /// 生成的 `res/`（无 `res` 输入时）。
    pub(crate) generated_res: PathBuf,
    /// （res 目录, `aapt2 compile` 输出）对：生成 res 在前，输入的 res 目录按给定顺序在后。
    pub(crate) compiled: Vec<(PathBuf, PathBuf)>,
    /// `aapt2 link` 的二进制 APK。
    pub(crate) linked: PathBuf,
    /// `aapt2 link --proto-format` 的 proto APK（AAB 模块源）。
    pub(crate) proto: PathBuf,
    /// d8 输出目录。
    pub(crate) dex_dir: PathBuf,
    /// 补完 lib / assets / dex 的 APK（zipalign 之前）。
    pub(crate) assembled: PathBuf,
    /// AAB 模块 zip。
    pub(crate) module: PathBuf,
    /// bundletool 的 `BundleConfig.json`。
    pub(crate) config: PathBuf,
    /// 最终未签名 APK。
    pub(crate) apk: PathBuf,
    /// 最终 AAB。
    pub(crate) aab: PathBuf,
    /// bundletool 产出的 APK 集。
    pub(crate) apks: PathBuf,
    /// 生效的 `versionCode`（显式值优先，否则由语义化版本派生）。
    pub(crate) version_code: u32,
    /// 生效的 `versionName`（产品语义化版本）。
    pub(crate) version_name: String,
    /// 生效的 `targetSdkVersion`（`0` → SDK 内最新平台）。
    pub(crate) target_sdk: u32,
}

/// 推导暂存与产物路径（只读输入与已解析的工具链）。
pub(crate) fn stage(inputs: &BundleInputs, android: &AndroidInputs, tools: &AndroidTools) -> Stage {
    let root = inputs
        .out_dir
        .join(format!("{}-android.stage", inputs.product.kebab_name()));
    let base = format!("{}-{}", inputs.product.kebab_name(), inputs.product.version);
    let generated_res = root.join("generated-res");
    let mut compiled = Vec::new();
    if android.res.is_empty() {
        compiled.push((generated_res.clone(), root.join("generated-res.zip")));
    }
    for (index, dir) in android.res.iter().enumerate() {
        compiled.push((dir.clone(), root.join(format!("res-{index}.zip"))));
    }
    Stage {
        manifest: android
            .manifest
            .clone()
            .unwrap_or_else(|| root.join("AndroidManifest.xml")),
        compiled,
        generated_res,
        linked: root.join("linked.apk"),
        proto: root.join("proto.apk"),
        dex_dir: root.join("dex"),
        assembled: root.join("assembled.apk"),
        module: root.join("base.zip"),
        config: root.join("BundleConfig.json"),
        apk: inputs.out_dir.join(format!("{base}-unsigned.apk")),
        aab: inputs.out_dir.join(format!("{base}.aab")),
        apks: inputs.out_dir.join(format!("{base}.apks")),
        version_code: derive_version_code(&inputs.product.version, android.version_code),
        version_name: inputs.product.version.clone(),
        target_sdk: target_sdk(android, tools),
        root,
    }
}

/// aapt2 命令序列：每个 res 目录一条 `compile` → 二进制 `link` → proto `link`。
pub(crate) fn aapt2_commands(
    stage: &Stage,
    android: &AndroidInputs,
    tools: &AndroidTools,
) -> Vec<Command> {
    let aapt2 = path_arg(&tools.aapt2);
    // 二进制与 proto 两态只差 `--proto-format` 与输出路径。
    let link = |out: &Path, proto: bool| {
        let mut args: Vec<String> = vec!["link".to_string()];
        if proto {
            args.push("--proto-format".to_string());
        }
        args.extend([
            "-o".to_string(),
            path_arg(out),
            "--manifest".to_string(),
            path_arg(&stage.manifest),
            "-I".to_string(),
            path_arg(&tools.android_jar),
            "--min-sdk-version".to_string(),
            android.min_sdk.to_string(),
            "--target-sdk-version".to_string(),
            stage.target_sdk.to_string(),
            "--version-code".to_string(),
            stage.version_code.to_string(),
            "--version-name".to_string(),
            stage.version_name.clone(),
        ]);
        // 语言裁剪：aapt2 的开关是 `-c`（可重复；该版本没有 `--config`）。
        for locale in &android.locales {
            args.push("-c".to_string());
            args.push(locale.clone());
        }
        for (_, zip) in &stage.compiled {
            args.push(path_arg(zip));
        }
        with_source_date(Command::new(aapt2.clone(), args))
    };

    let mut commands = Vec::new();
    for (dir, zip) in &stage.compiled {
        // compile 的源路径会嵌进 proto 资源表（实测：绝对路径使 AAB 随构建目录漂移），
        // 故 cwd 落在 res 的父目录、`--dir` 只给目录名——嵌入路径与绝对构建目录无关。
        let parent = dir.parent().unwrap_or_else(|| Path::new("."));
        let name = dir
            .file_name()
            .map_or_else(|| path_arg(dir), |n| n.to_string_lossy().into_owned());
        commands.push(with_source_date(
            Command::new(
                aapt2.clone(),
                [
                    "compile".to_string(),
                    "--dir".to_string(),
                    name,
                    "-o".to_string(),
                    path_arg(zip),
                ],
            )
            .in_dir(parent),
        ));
    }
    commands.push(link(&stage.linked, false));
    commands.push(link(&stage.proto, true));
    commands
}

/// bundletool 三步（`java -jar`）：组装 AAB → 校验 → 生成 APK 集。
pub(crate) fn bundletool_commands(java: &Path, jar: &Path, stage: &Stage) -> [Command; 3] {
    let java = path_arg(java);
    let jar = path_arg(jar);
    let aab = path_arg(&stage.aab);
    let run = |args: Vec<String>| with_source_date(Command::new(java.clone(), args));
    [
        run(vec![
            "-jar".to_string(),
            jar.clone(),
            "build-bundle".to_string(),
            format!("--modules={}", path_arg(&stage.module)),
            format!("--output={aab}"),
            format!("--config={}", path_arg(&stage.config)),
            "--overwrite".to_string(),
        ]),
        run(vec![
            "-jar".to_string(),
            jar.clone(),
            "validate".to_string(),
            format!("--bundle={aab}"),
        ]),
        run(vec![
            "-jar".to_string(),
            jar,
            "build-apks".to_string(),
            format!("--bundle={aab}"),
            format!("--output={}", path_arg(&stage.apks)),
            "--overwrite".to_string(),
        ]),
    ]
}

/// 可复现构建：`SOURCE_DATE_EPOCH` 存在时注入（aapt2 / java / d8 / zipalign），未设置则不注入。
pub(crate) fn with_source_date(mut command: Command) -> Command {
    if let Ok(epoch) = std::env::var("SOURCE_DATE_EPOCH") {
        command = command.with_env("SOURCE_DATE_EPOCH", epoch);
    }
    command
}
