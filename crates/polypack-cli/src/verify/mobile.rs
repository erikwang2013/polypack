//! 移动端校验腿：iOS codesign / HarmonyOS HAP / 快应用 lint。
use super::*;

/// iOS 腿（`codesign-verify` / `spctl`）：`.app` 就位且已签名 → 跑 polypack-sign 的同源校验计划。
pub(crate) fn verify_ios(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let app = crate::sign::ios_app(project, spec);
    if !app.is_dir() {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 不存在（先跑 polypack build 把产物流到打包暂存目录）",
                spec.id,
                app.display()
            ),
        );
        return Ok(false);
    }
    // 已签名判定沿用 zip 签名块的同款思路：`_CodeSignature/CodeResources` 是 codesign 的落点
    if !app.join("_CodeSignature").join("CodeResources").is_file() {
        warning(
            events,
            &format!(
                "目标 {} 未校验：产物未签名（{} 缺 `_CodeSignature/CodeResources`）——校验器对未签名产物\
                 无从谈起，先跑签名（sign 阶段 / polypack retry）",
                spec.id,
                app.display()
            ),
        );
        return Ok(false);
    }
    // 「命令计划正确生成」是本阶段的运行时前置：命令序由 polypack-sign 组装（`codesign --verify
    // --deep --strict` + `spctl --assess`），空计划意味着注册表与 polypack-sign 脱节——如实跳过，
    // 绝不假装校验过
    let plan = polypack_sign::ios::plan_verify(&app);
    if plan.commands.is_empty() {
        warning(
            events,
            &format!(
                "目标 {} 未校验：polypack-sign 未给出校验计划（注册表脱节）",
                spec.id
            ),
        );
        return Ok(false);
    }
    // 执行：非 macOS 宿主在 `require_macos` 处得到 E_SIG_0001（skip-if-missing）
    match polypack_sign::ios::verify(&app) {
        Ok(_) => {
            // 一次执行给声明的每个 id 一份判决（计划同源：两个 id 是同一份 plan 的两条命令）
            for id in ids {
                events.emit(&BuildEvent::Verified {
                    checker: id.clone(),
                    ok: true,
                    target: Some(spec.id.clone()),
                });
            }
            Ok(true)
        }
        Err(err @ polypack_sign::SignError::ToolMissing { .. }) => {
            warning(events, &format!("目标 {} 未校验：{err}", spec.id));
            Ok(false)
        }
        Err(other) => Err(crate::sign::sign_error(other).into()),
    }
}

/// HarmonyOS 签名腿（`hap-sign-verify`）：hap-sign-tool `verify-app` 就地校验已签名 HAP。
pub(crate) fn verify_hap_sign(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let Some((hap, signed)) = hap_for_verify(project, spec) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 HAP（先跑 polypack build 把产物流到打包暂存目录）",
                spec.id,
                project::app_packages_root(project).join(&spec.id).display()
            ),
        );
        return Ok(false);
    };
    if !signed {
        warning(
            events,
            &format!(
                "目标 {} 未校验：产物未签名（{}）——签名校验对未签名件无从谈起，先跑签名（sign 阶段 / polypack retry）",
                spec.id,
                hap.display()
            ),
        );
        return Ok(false);
    }
    // 执行：缺 java / hap-sign-tool 按 E_SIG_0001 归入跳过；签名非法以 E_SIG_0003 硬失败
    match polypack_sign::harmony::verify(&hap) {
        Ok(evidence) => {
            warning(
                events,
                &format!("目标 {} 的 HAP 签名校验：{}", spec.id, evidence),
            );
            for id in ids {
                events.emit(&BuildEvent::Verified {
                    checker: id.clone(),
                    ok: true,
                    target: Some(spec.id.clone()),
                });
            }
            Ok(true)
        }
        Err(err @ polypack_sign::SignError::ToolMissing { .. }) => {
            warning(events, &format!("目标 {} 未校验：{err}", spec.id));
            Ok(false)
        }
        Err(other) => Err(crate::sign::sign_error(other).into()),
    }
}

/// HarmonyOS 结构腿（`hap-structure-check`）：与 HAP 打包器同一份结构检查（必需条目 + 清单字段）。
pub(crate) fn verify_hap_structure(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let Some((hap, _signed)) = hap_for_verify(project, spec) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 HAP（先跑 polypack build 把产物流到打包暂存目录）",
                spec.id,
                project::app_packages_root(project).join(&spec.id).display()
            ),
        );
        return Ok(false);
    };
    match polypack_bundle::check_hap_structure(&hap) {
        Ok(structure) => {
            warning(
                events,
                &format!(
                    "目标 {} 的 HAP 结构检查：{} 条条目，bundleName {}，versionCode {}（模块 {}）",
                    spec.id,
                    structure.entries.len(),
                    structure.bundle_name,
                    structure.version_code,
                    structure.module_name
                ),
            );
            for id in ids {
                events.emit(&BuildEvent::Verified {
                    checker: id.clone(),
                    ok: true,
                    target: Some(spec.id.clone()),
                });
            }
            Ok(true)
        }
        // 结构非法是产物缺陷（不是环境缺失）：如实硬失败，绝不降级成跳过
        Err(err) => Err(bundle_diagnostic(spec, &err).into()),
    }
}

/// 快应用 `.rpk` lint 腿（`hap-toolkit-lint`，T-M3-12）：产物 `dist/*.rpk` → rpk 结构（必需
/// 条目）→ rpk 内 `manifest.json`（hap build 的合并产物）与源 `src/manifest.json` 交叉核对 →
/// 在 hap-toolkit 的 `validate.js`（`validateJson`：ajv + manifest-schema，即 hap-toolkit
/// 「lint」的本体）上过 schema 校验。
///
/// 环境槽语义（口径同其它腿）：工具链不在场（hap-toolkit / node）或产物无 `.rpk`（打包时
/// 工具缺席）→ 告警跳过；rpk 结构缺陷 / 清单交叉不符 / schema 命中 → 硬失败（产物缺陷不降级）。
pub(crate) fn verify_quickapp_lint(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project)
        .join(&spec.id)
        .join(MINIAPP_DIR);
    let Some((rpk, count)) = quickapp_rpk(&staged) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 dist/*.rpk（打包时 hap-toolkit 不在场——装齐工具链后\
                 重跑 polypack build 再校验）",
                spec.id,
                staged.display()
            ),
        );
        return Ok(false);
    };
    if count > 1 {
        warning(
            events,
            &format!(
                "目标 {} 的产物有 {count} 份 .rpk（取最新一份 {}）",
                spec.id,
                rpk.display()
            ),
        );
    }
    // 工具链（hap-toolkit 安装根 + node）：缺席按环境槽跳过，绝不假装校验过
    let root = match polypack_bundle::quickapp_hap_root() {
        Ok(root) => root,
        Err(reason) => {
            warning(events, &format!("目标 {} 未校验：{reason}", spec.id));
            return Ok(false);
        }
    };
    let Some(node) = polypack_bundle::exec::tool_path("node") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：PATH 里没有 node（schema 校验经 hap-toolkit 的 node 实现承载）",
                spec.id
            ),
        );
        return Ok(false);
    };

    // 结构：rpk 必需条目齐备（真跑实证的条目面）
    let entries = polypack_bundle::zipwrite::entry_names(&rpk).map_err(|err| {
        quickapp_defect(
            spec,
            format!("{} 不是可读的 zip 容器：{err}", file_label(&rpk)),
        )
    })?;
    for required in ["manifest.json", "app.js", "META-INF/CERT"] {
        if !entries.iter().any(|name| name == required) {
            return Err(quickapp_defect(
                spec,
                format!(
                    "{} 缺必需条目 {required}（hap build 产物面漂移）",
                    file_label(&rpk)
                ),
            )
            .into());
        }
    }
    let manifest_text = match polypack_bundle::zipwrite::entry_text(&rpk, "manifest.json")
        .map_err(|err| quickapp_defect(spec, format!("读 manifest.json 失败：{err}")))?
    {
        Some(text) => text,
        None => {
            return Err(
                quickapp_defect(spec, format!("{} 缺 manifest.json", file_label(&rpk))).into(),
            );
        }
    };
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text)
        .map_err(|err| quickapp_defect(spec, format!("rpk 内 manifest.json 非法 JSON：{err}")))?;

    // 源清单交叉核对（打包器组装的 src/manifest.json 是事实来源）
    let source_manifest = staged.join("src").join("manifest.json");
    if source_manifest.is_file() {
        let source = std::fs::read_to_string(&source_manifest)
            .map_err(|err| quickapp_defect(spec, format!("读源清单失败：{err}")))?;
        let source: serde_json::Value = serde_json::from_str(&source)
            .map_err(|err| quickapp_defect(spec, format!("源清单非法 JSON：{err}")))?;
        for key in ["package", "versionName", "versionCode"] {
            if manifest.get(key) != source.get(key) {
                return Err(quickapp_defect(
                    spec,
                    format!(
                        "rpk 内 manifest.{key}（{}）与源清单（{}）不一致",
                        manifest
                            .get(key)
                            .cloned()
                            .unwrap_or(serde_json::Value::Null),
                        source.get(key).cloned().unwrap_or(serde_json::Value::Null)
                    ),
                )
                .into());
            }
        }
    } else {
        warning(
            events,
            &format!(
                "目标 {} 的源清单缺席（{}）——交叉核对跳过，只做 rpk 内 schema 校验",
                spec.id,
                source_manifest.display()
            ),
        );
    }

    // schema 校验：真 hap-toolkit 的 validateJson（stdlib stdin 传 manifest，驱动见常量）
    let schema_errors = match run_hap_lint(&node, &root, &manifest_text) {
        Ok(errors) => errors,
        Err(reason) => {
            warning(events, &format!("目标 {} 未校验：{reason}", spec.id));
            return Ok(false);
        }
    };
    if !schema_errors.is_empty() {
        return Err(quickapp_defect(
            spec,
            format!(
                "hap-toolkit schema 校验命中 {} 项：{}",
                schema_errors.len(),
                schema_errors.join("；")
            ),
        )
        .into());
    }
    warning(
        events,
        &format!(
            "目标 {} 的 .rpk 校验：{} 条目，manifest package={} versionName={}（hap-toolkit validateJson 通过）",
            spec.id,
            entries.len(),
            manifest
                .get("package")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("(缺)"),
            manifest
                .get("versionName")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("(缺)")
        ),
    );
    for id in ids {
        events.emit(&BuildEvent::Verified {
            checker: id.clone(),
            ok: true,
            target: Some(spec.id.clone()),
        });
    }
    Ok(true)
}

/// 产物里的 `.rpk` 定位：`<staged>/dist/*.rpk`（排序取最新一份）；返回 `(路径, 份数)`。
pub(crate) fn quickapp_rpk(staged: &Path) -> Option<(PathBuf, usize)> {
    let dist = staged.join(DIST_DIR);
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(&dist)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rpk"))
        .collect();
    candidates.sort();
    let count = candidates.len();
    candidates.pop().map(|path| (path, count))
}

/// lint 驱动（`node -e` 嵌入）：在 hap-toolkit 安装根上解析 `validate.js`，从 stdin 读
/// manifest JSON，把 `validateJson` 的判决按一行 JSON 打到 stdout。
///
/// 用 `node -e` + stdin（不落临时文件、不依赖 node_modules 解析 cwd）：`createRequire`
/// 以安装根的 `package.json` 为基准，`validate.js` 的依赖（ajv / ajv-errors / manifest-schema /
/// @hap-toolkit/*）按真安装布局解析（真跑实证：2.1.1 hoisted 与嵌套两种布局都命中）。
pub(crate) const HAP_LINT_DRIVER: &str = r#"const path = require('path');
const [kit] = process.argv.slice(-1);
const createRequire = require('module').createRequire;
const req = createRequire(path.join(kit, 'package.json'));
const validate = req(path.join(kit, 'lib/gen-webpack-conf/validate.js'));
let text = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => { text += chunk; });
process.stdin.on('end', () => {
  const manifest = JSON.parse(text);
  const errors = validate.validateJson(manifest, 'manifest.json');
  console.log(JSON.stringify({ ok: errors.length === 0, errors: errors.map((e) => e.message) }));
});"#;

/// 跑 lint 驱动；`Ok(errors)` = 驱动判决的 schema 错误清单（空 = 通过），
/// `Err(reason)` = 环境侧执行失败（驱动起不来 / 非零退出 / 输出非法——按跳过语义上抛）。
pub(crate) fn run_hap_lint(
    node: &Path,
    root: &Path,
    manifest: &str,
) -> Result<Vec<String>, String> {
    use std::io::Write as _;

    let mut child = std::process::Command::new(node)
        .arg("-e")
        .arg(HAP_LINT_DRIVER)
        .arg(root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|err| format!("lint 驱动（node）启动失败：{err}"))?;
    {
        let mut stdin = child.stdin.take().expect("已管道化 stdin");
        stdin
            .write_all(manifest.as_bytes())
            .map_err(|err| format!("lint 驱动写入失败：{err}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|err| format!("lint 驱动等待失败：{err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "lint 驱动退出码 {}：{}（hap-toolkit 安装须完整，含其依赖）",
            output.status,
            stderr.trim().chars().take(400).collect::<String>()
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let value: serde_json::Value = serde_json::from_str(line.trim())
        .map_err(|err| format!("lint 驱动输出非法 JSON：{err}"))?;
    let errors = value
        .get("errors")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| item.as_str().unwrap_or("(非字符串错误项)").to_string())
                .collect::<Vec<String>>()
        })
        .ok_or_else(|| "lint 驱动输出缺 errors 字段".to_string())?;
    if value.get("ok").and_then(serde_json::Value::as_bool) != Some(true) && errors.is_empty() {
        return Err("lint 驱动判决非法（ok=false 但无错误清单）".to_string());
    }
    Ok(errors)
}

/// `.rpk` 产物缺陷诊断（产物缺陷硬失败，不降级成跳过）。
pub(crate) fn quickapp_defect(spec: &TargetSpec, message: impl Into<String>) -> Diagnostic {
    Diagnostic::error(
        codes::E_VERIFY_0003,
        format!("目标 {} 的 .rpk 校验失败：{}", spec.id, message.into()),
    )
    .with_hint("修打包输入后重跑 polypack build --target quickapp（hap-toolkit 在场时重出 .rpk）")
}

/// 校验对象 HAP：优先已签名件（`<未签名名>-signed.hap` 约定，否则 `*-signed.hap` 扫描——
/// 签名器产物命名 `polypack_sign::harmony::signed_output`）；缺已签名件时退化到未签名 HAP，
/// 供结构检查（对未签件同样成立）；返回 `(路径, 是否已签名)`。
pub(crate) fn hap_for_verify(project: &Project, spec: &TargetSpec) -> Option<(PathBuf, bool)> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let preferred = staged.join(format!(
        "{}-signed.hap",
        crate::sign::unsigned_name_for(project, "hap")
    ));
    if preferred.is_file() {
        return Some((preferred, true));
    }
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(&staged)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with("-signed.hap"))
        })
        .collect();
    candidates.sort();
    if let Some(found) = candidates.into_iter().next() {
        return Some((found, true));
    }
    crate::sign::unsigned_hap(project, spec).map(|path| (path, false))
}
