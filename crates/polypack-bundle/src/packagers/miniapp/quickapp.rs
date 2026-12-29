//! 快应用编译工程组装与 `.rpk` 构建。

use super::*;

// ---------------------------------------------------------------- 快应用编译工程

/// 打包：组装 hap-toolkit 就绪的编译工程（`src/manifest.json` + `src/app.ux` + 页面）。
///
/// shortcut: 工程清单取产品元数据 + 最小展示配置；快应用 API 面 / 安全区适配归 T-M3-12
/// （真 `hap build` + lint 校验后再补）。
pub(crate) fn package_quickapp(
    inputs: &BundleInputs,
    spec: &TargetSpec,
) -> Result<Artifact, BundleError> {
    let plan = QuickApp.plan(inputs, spec)?;
    let product = &inputs.product;
    let dir = miniapp_dir(inputs);
    let src = dir.join("src");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(src.join("pages").join("index")).map_err(io_err(&src))?;

    // 快应用 versionCode：与 Android 同一条派生（主*10000+次*100+补）
    let version_code = crate::packagers::android::derive_version_code(&product.version, None);
    let (major, minor, patch) = version_parts(&product.version);
    // 必填字段面 = hap-toolkit 2.1.1 的 manifest schema（真跑实证：缺 icon / config /
    // router.entry 时 `hap build` 报 schema 错误；icon 路径相对 `src/`）。
    let manifest = serde_json::json!({
        "package": product.identifier,
        "name": product.name,
        "icon": "logo.png",
        "versionName": product.version,
        "versionCode": version_code,
        "minPlatformVersion": 1070,
        "features": [],
        "deviceTypeList": ["phone"],
        "config": { "designWidth": 750, "logLevel": "log" },
        "router": {
            "entry": "pages/index",
            "pages": { "pages/index": { "component": "index" } },
        },
        "display": {
            "titleBarBackgroundColor": "#f8fafc",
            "titleBarTextColor": "#0f172a",
            "titleBarText": product.name,
        },
    });
    let text = serde_json::to_string_pretty(&manifest).map_err(|error| BundleError::Io {
        path: src.join("manifest.json"),
        source: std::io::Error::other(error),
    })?;
    fsutil::write_text(&src.join("manifest.json"), &format!("{text}\n"))?;

    let app_ux = format!(
        "<script>\n\
         // PolyPack 编译工程入口（T-M3-06 生成的骨架：Taro 4 无 quickapp 平台插件，\n\
         // 快应用编译腿跳过——本工程即平台工具链（hap-toolkit）的输入，.rpk 由 hap build 产出）\n\
         export default {{\n\
         \x20 onCreate() {{\n\
         \x20   console.log('POLYPACK_QUICKAPP target=quickapp version={version}')\n\
         \x20 }},\n\
         }}\n\
         </script>\n",
        version = product.version
    );
    fsutil::write_text(&src.join("app.ux"), &app_ux)?;

    let page_ux = format!(
        "<!-- 示例页（与 Taro 侧 createExamplePage 语义同形：标题 / 版本行 / 计数按钮 / 重置） -->\n\
         <template>\n\
         \x20 <div class=\"card\" id=\"card\">\n\
         \x20   <text class=\"title\">PolyPack App</text>\n\
         \x20   <text class=\"muted\">版本 {major}.{minor}.{patch} · 由 PolyPack 构建（polypack build --target quickapp）</text>\n\
         \x20   <input class=\"button\" type=\"button\" id=\"counter\" value=\"点击计数：{{{{clicks}}}}\" onclick=\"press\" />\n\
         \x20   <input class=\"button\" type=\"button\" id=\"reset\" value=\"重置\" onclick=\"reset\" />\n\
         \x20 </div>\n\
         </template>\n\
         <script>\n\
         export default {{\n\
         \x20 data() {{\n\
         \x20   return {{ clicks: 0 }}\n\
         \x20 }},\n\
         \x20 press() {{\n\
         \x20   this.clicks += 1\n\
         \x20 }},\n\
         \x20 reset() {{\n\
         \x20   this.clicks = 0\n\
         \x20 }},\n\
         }}\n\
         </script>\n\
         <style>\n\
         .card {{\n\
         \x20 flex-direction: column;\n\
         \x20 padding: 24px;\n\
         }}\n\
         .title {{\n\
         \x20 font-size: 32px;\n\
         \x20 font-weight: bold;\n\
         \x20 color: #0f172a;\n\
         }}\n\
         .muted {{\n\
         \x20 font-size: 24px;\n\
         \x20 color: #64748b;\n\
         }}\n\
         .button {{\n\
         \x20 margin-top: 16px;\n\
         \x20 background-color: #ea580c;\n\
         \x20 color: #ffffff;\n\
         \x20 border-radius: 12px;\n\
         }}\n\
         </style>\n"
    );
    fsutil::write_text(&src.join("pages").join("index").join("index.ux"), &page_ux)?;

    // manifest.icon 的实体文件（hap-toolkit 真跑实证：schema 要求 icon 字段，打包按 src/ 下取图）
    std::fs::write(src.join("logo.png"), QUICKAPP_LOGO_PNG)
        .map_err(io_err(&src.join("logo.png")))?;
    // 设备细分配置：hap-toolkit 的 device-type-plugin 按 deviceTypeList 找 `config-<device>.json`
    // 深合并进 manifest（真跑实证：缺席只 WARN，但如实补齐——空对象 = 无逐设备覆盖）
    fsutil::write_text(&src.join("config-phone.json"), "{}\n")?;

    // 工程元数据：hap-toolkit 的 `hap build` 从工程根读 package.json（init 模板同形）
    let package_json = format!(
        "{{\n  \"name\": \"{}\",\n  \"version\": \"{}\",\n  \"toolkitVersion\": \"2.1.1\",\n  \
         \"deviceTypeList\": [\"phone\"]\n}}\n",
        product.kebab_name(),
        product.version
    );
    fsutil::write_text(&dir.join("package.json"), &package_json)?;

    let bridge_note = stage_bridge(inputs, &src, QUICKAPP.id)?;

    // `.rpk` 收口（T-M3-12）：hap-toolkit 在场真跑 `hap build`；缺席如实跳过（编译工程照常交付）
    let rpk_note = build_rpk(&dir)?;

    let mut notes = vec![
        format!(
            "编译工程：{}（hap-toolkit 就绪：src/manifest.json + src/app.ux + src/pages/index/index.ux）",
            dir.display()
        ),
        "Taro 编译腿跳过：Taro 4 无 quickapp 平台插件（npm 未发布 @tarojs/plugin-platform-quickapp）\
         ——快应用不走 Taro 编译，工程由本打包器组装"
            .to_string(),
        "manifest 必填面（icon / config / router.entry）与 src/config-phone.json 按 hap-toolkit \
         2.1.1 的 schema 补齐（真跑 `hap build` 实证）；icon 为 32×32 占位 PNG（商店提审素材不在本环节）"
            .to_string(),
        rpk_note,
        format!(
            "快应用调试器 / 平台预览：本机无（R4：自动化止步提审）；工程清单 package={} versionCode={version_code}",
            product.identifier
        ),
    ];
    if let Some(note) = bridge_note {
        notes.push(note);
    }
    for skipped in &plan.skipped {
        notes.push(format!("跳过：{}（{}）", skipped.tool, skipped.reason));
    }

    fsutil::dir_artifact(QUICKAPP.id, QUICKAPP.format, &dir, notes)
}

/// hap-toolkit 真跑腿（T-M3-12）：在组装好的编译工程里执行 `hap build`，收 `dist/*.rpk`。
///
/// 三态语义（与 [`exec`] 的环境槽口径一致）：
/// - **工具缺席**（`POLYPACK_HAP` 未设且 PATH 无 `hap`，或 `POLYPACK_HAP` 指了不存在的路径）
///   = 跳过：返回 notes 行的跳过说明，编译工程照常交付（本地无工具链不红）；
/// - **工具在场但构建失败** = 硬失败（`ToolFailed` 直出，产物缺陷不降级成跳过）；
/// - **构建成功** = 清掉中间物（`node_modules/` 的 babel 缓存 + `build/`，真跑实证的落点），
///   返回 `.rpk` 清单 notes 行。
pub(crate) fn build_rpk(dir: &Path) -> Result<String, BundleError> {
    let hap = match hap_cli() {
        Ok(path) => path,
        Err(reason) => {
            return Ok(format!(
                "跳过：hap-toolkit（{reason}）——dist/*.rpk 未产出，装齐工具链后重跑"
            ));
        }
    };
    exec::run(&Command::new(hap.display().to_string(), ["build"]).in_dir(dir))?;
    // 中间物清理：hap build 的 babel-loader 缓存与 webpack 中间目录（真跑实证：
    // <工程>/node_modules/.cache 与 <工程>/build/，都不属交付面）
    for leftover in ["node_modules", "build"] {
        let path = dir.join(leftover);
        if path.is_dir() {
            std::fs::remove_dir_all(&path).map_err(io_err(&path))?;
        }
    }
    let dist = dir.join(DIST_DIR);
    let mut rpks: Vec<PathBuf> = std::fs::read_dir(&dist)
        .map_err(io_err(&dist))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rpk"))
        .collect();
    rpks.sort();
    if rpks.is_empty() {
        return Err(BundleError::InvalidInput {
            packager: QUICKAPP.id,
            field: "dist(*.rpk)",
            value: dist.display().to_string(),
            reason: "hap build 报成功但 dist/ 里没有 .rpk——工具链与工程形态不匹配".to_string(),
        });
    }
    let described: Vec<String> = rpks
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bytes = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
            format!("{name}（{bytes} 字节）")
        })
        .collect();
    Ok(format!(
        ".rpk：dist/{}（hap build 真跑；hap-toolkit 盖章产物——zip / build.txt 带时间戳，\
         不参与复现逐字节比对）",
        described.join("、")
    ))
}

/// hap-toolkit CLI 定位：`POLYPACK_HAP`（直指 hap-toolkit 的 `bin/hap`）优先，其次 PATH。
///
/// `Err(reason)` = 环境缺工具（**不是**本目标的失败）：打包腿降级为 notes 里的跳过说明；
/// verify 侧（[`quickapp_hap_root`]）同口径跳过 lint 腿。
pub(crate) fn hap_cli() -> Result<PathBuf, String> {
    if let Some(value) = std::env::var_os("POLYPACK_HAP") {
        let path = PathBuf::from(&value);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "POLYPACK_HAP={} 不存在（应指向 hap-toolkit 的 bin/hap）",
            path.display()
        ));
    }
    exec::tool_path("hap").ok_or_else(|| {
        "PATH 里没有 hap（npm i -D hap-toolkit，或设 POLYPACK_HAP=<...>/node_modules/.bin/hap）"
            .to_string()
    })
}

/// hap-toolkit 安装根（`lib/gen-webpack-conf/validate.js` 所在；verify 侧 lint 腿入口）。
///
/// 从 CLI 路径反推（`<root>/bin/<cli>` → `<root>`，真跑布局：`.bin/hap → hap-toolkit/bin/index.js`）。
/// `Err(reason)` = 环境缺工具，语义同 [`hap_cli`]。
pub fn quickapp_hap_root() -> Result<PathBuf, String> {
    let cli = hap_cli()?;
    let canonical = std::fs::canonicalize(&cli).unwrap_or(cli);
    let candidate = canonical.parent().and_then(Path::parent);
    match candidate {
        Some(root) if root.join(HAP_VALIDATE_REL).is_file() => {
            Ok(fsutil::strip_verbatim_prefix(root.into()))
        }
        _ => Err(format!(
            "从 {} 推不出 hap-toolkit 安装根（须含 {HAP_VALIDATE_REL}）",
            canonical.display()
        )),
    }
}

/// lint 实证锚点相对 hap-toolkit 安装根的路径（2.1.1 真跑定位：`validate.js` 导出
/// `validateJson`，即 hap-toolkit 的 manifest schema 校验本体）。
pub(crate) const HAP_VALIDATE_REL: &str = "lib/gen-webpack-conf/validate.js";
