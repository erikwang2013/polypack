//! Taro 三目标（微信 / 支付宝 / 抖音）编译与代码包断言。

use super::*;

// ---------------------------------------------------------------- Taro 三目标

/// 计划：白名单预检 → Taro 编译（产物直落本目标的 `dist/`）。
pub(crate) fn plan_taro(
    inputs: &BundleInputs,
    spec: &TargetSpec,
    mini: &MiniSpec,
) -> Result<BundlePlan, BundleError> {
    check_format(spec, mini)?;
    let host = resolve_host(inputs, mini)?;
    let taro = taro_cli(&host, mini)?;
    let guard = apiguard_cli(&host, mini)?;

    Ok(BundlePlan::new()
        // 1. 宿主 API 白名单预检（越界调用构建期拒绝，非零退出即中止本目标）
        .with_command(
            Command::new(
                "node",
                [
                    guard.display().to_string(),
                    host.join("src").display().to_string(),
                ],
            )
            .in_dir(&host),
        )
        // 2. Taro 编译：平台经 --type 切换，产物目录经 POLYPACK_OUTPUT_ROOT 注入
        .with_command(
            Command::new(
                taro.display().to_string(),
                ["build", "--type", mini.taro_type()],
            )
            .in_dir(&host)
            .with_env(
                "POLYPACK_OUTPUT_ROOT",
                dist_dir(inputs).display().to_string(),
            ),
        ))
}

/// 打包：跑计划 → 结构断言 → 描述符归一 → 目录产物。
pub(crate) fn package_taro(
    inputs: &BundleInputs,
    spec: &TargetSpec,
    mini: &MiniSpec,
) -> Result<Artifact, BundleError> {
    let plan = plan_taro(inputs, spec, mini)?;
    let host = resolve_host(inputs, mini)?;
    let dir = miniapp_dir(inputs);
    let dist = dist_dir(inputs);
    // 与 web 的 site/ 同口径：整份替换，不留上一轮残留
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(io_err(&dir))?;

    exec::run_all(&plan.commands)?;
    assert_code_package(&dist, mini)?;
    let bridge_note = stage_bridge(inputs, &dist, mini.id)?;

    let mut notes = vec![
        format!(
            "代码包：{}（taro build --type {}）",
            dist.display(),
            mini.taro_type()
        ),
        // devtools 预览腿：本机无官方工具链（Linux 宿主），如实标注而非伪造
        format!(
            "预览：{}打开 {}（miniprogramRoot=./dist/）——本机无 devtools，预览腿 SKIP-with-print",
            mini.devtools,
            dir.display()
        ),
        "编译前已过宿主 API 白名单预检（@polypack/adapter-taro/bin/check-api.mjs）".to_string(),
    ];
    if let Some(note) = bridge_note {
        notes.push(note);
    }
    if mini.descriptor_target.is_some() {
        notes.push(write_descriptor(&dir, &host, mini)?);
    }
    for skipped in &plan.skipped {
        notes.push(format!("跳过：{}（{}）", skipped.tool, skipped.reason));
    }

    fsutil::dir_artifact(mini.id, mini.format, &dir, notes)
}

/// 代码包结构断言（devtools 缺席时的替代证据）：应用级四件套 + 页面三件套齐备，
/// 路由 / 装配标记 / 示例页标记在产物里。
///
/// 与真跑输出对齐的两个事实（T-M3-06 实证）：页面**没有**独立样式文件——Taro 把页面样式
/// 上提到应用级 `app.<style>`（断言它即可）；页面节点树由运行时序列化进 Taro 模板引擎，
/// 静态页面标记只有一行 base 导入 + `taro_tmpl` 桥接（`id="counter"` 之类的节点锚点
/// 不落在标记文件里，桥接行即结构证据）。
pub(crate) fn assert_code_package(dist: &Path, mini: &MiniSpec) -> Result<(), BundleError> {
    let required = [
        "app.json".to_string(),
        "app.js".to_string(),
        format!("app.{}", mini.style),
        format!("base.{}", mini.markup),
        format!("{PAGE}.js"),
        format!("{PAGE}.json"),
        format!("{PAGE}.{}", mini.markup),
    ];
    for rel in &required {
        if !dist.join(rel).is_file() {
            return Err(BundleError::InvalidInput {
                packager: mini.id,
                field: "dist(代码包)",
                value: rel.clone(),
                reason: format!(
                    "Taro 编译产物缺 {rel}——编译未产出完整代码包（{}）",
                    dist.display()
                ),
            });
        }
    }

    let app_json = read_text(&dist.join("app.json"))?;
    if !app_json.contains(PAGE) {
        return Err(BundleError::InvalidInput {
            packager: mini.id,
            field: "dist(app.json)",
            value: PAGE.to_string(),
            reason: "代码包路由清单不含装配页（app.config 的 pages 声明未进产物）".to_string(),
        });
    }
    let app_js = read_text(&dist.join("app.js"))?;
    if !app_js.contains(APP_MARKER) {
        return Err(BundleError::InvalidInput {
            packager: mini.id,
            field: "dist(app.js)",
            value: APP_MARKER.to_string(),
            reason: "app bundle 缺装配自检标记（宿主 app.js 的装配链未进产物）".to_string(),
        });
    }
    let page_js = read_text(&dist.join(format!("{PAGE}.js")))?;
    for marker in PAGE_MARKERS {
        if !page_js.contains(marker) {
            return Err(BundleError::InvalidInput {
                packager: mini.id,
                field: "dist(页面 bundle)",
                value: marker.to_string(),
                reason: "页面 bundle 缺示例页标记（装配层页面未进产物）".to_string(),
            });
        }
    }
    let markup = read_text(&dist.join(format!("{PAGE}.{}", mini.markup)))?;
    let base_import = format!("base.{}", mini.markup);
    for anchor in [base_import.as_str(), "taro_tmpl"] {
        if !markup.contains(anchor) {
            return Err(BundleError::InvalidInput {
                packager: mini.id,
                field: "dist(页面标记)",
                value: anchor.to_string(),
                reason: "页面标记缺模板桥接（base 导入 / taro_tmpl 模板未进产物）".to_string(),
            });
        }
    }
    Ok(())
}

/// devtools 描述符：宿主侧源文件（[`MiniSpec::descriptor_source`]，如抖音的 `project.tt.json`）
/// 读出后 `miniprogramRoot` 一律归一到 `./dist/`，以 [`MiniSpec::descriptor_target`] 名落地
/// （devtools 实际读的名字）；宿主无源文件时按目标生成最小描述符。返回 notes 行的来源说明。
pub(crate) fn write_descriptor(
    dir: &Path,
    host: &Path,
    mini: &MiniSpec,
) -> Result<String, BundleError> {
    let name = mini
        .descriptor_target
        .expect("调用方已判定描述符在场（descriptor_target 为 Some）");
    let source = host.join(mini.descriptor_source.unwrap_or(name));
    let (value, origin) = if source.is_file() {
        let text = read_text(&source)?;
        let mut value: serde_json::Value =
            serde_json::from_str(&text).map_err(|parse| BundleError::InvalidInput {
                packager: mini.id,
                field: "devtools 描述符",
                value: source.display().to_string(),
                reason: format!("JSON 解析失败：{parse}"),
            })?;
        value["miniprogramRoot"] = serde_json::Value::String("./dist/".to_string());
        (value, format!("源 {}", source.display()))
    } else {
        (
            serde_json::json!({
                "miniprogramRoot": "./dist/",
                "projectname": "polypack",
                "compileType": "miniprogram",
            }),
            "宿主无同名文件（按目标生成最小描述符）".to_string(),
        )
    };
    let text = serde_json::to_string_pretty(&value).map_err(|error| BundleError::Io {
        path: dir.join(name),
        source: std::io::Error::other(error),
    })?;
    fsutil::write_text(&dir.join(name), &format!("{text}\n"))?;
    Ok(format!("devtools 描述符：{name}（{origin}）"))
}
