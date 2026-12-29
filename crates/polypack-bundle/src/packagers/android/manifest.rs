//! AndroidManifest / 资源 / 图标 / 包名映射生成。

use super::*;

/// 最小清单（未给 `manifest` 输入时）：包名 / 版本 / `uses-sdk` / `application`。
///
/// `@string/app_name` 由生成的 `res/values/strings.xml`（无 `res` 输入时）或调用方的 res 提供；
/// `hasCode` 按有无 dex 输入取真；图标仅在同时生成 mipmap 时才引用。
/// TV 变体（`flavor.tv`）另加 Leanback 三行（T-M4-04 / ROADMAP §3.4）：
/// `android.software.leanback` required=true、`android.hardware.touchscreen` required=false、
/// `android:banner`（仅在输入 res 确有 `drawable*/tv_banner.*` 时引用——缺则省去，不伪造资源）。
/// AAOS 变体（`flavor.automotive`）只加 `android.hardware.type.automotive` required=true
/// （T-M6-11 / ROADMAP §3.7）。
/// Wear 变体（`flavor.wear`）只加 `android.hardware.type.watch` required=true
/// （T-M7-02 / ROADMAP §3.7 穿戴行）；minSdk 由 [`android_for`] 抬到下限。
pub(crate) fn generated_manifest(
    product: &ProductInfo,
    package: &str,
    android: &AndroidInputs,
    stage: &Stage,
    has_icon: bool,
    flavor: Flavor,
) -> String {
    let has_code = !android.dex_inputs.is_empty();
    let icon = if has_icon {
        " android:icon=\"@mipmap/ic_launcher\""
    } else {
        ""
    };
    let banner = if flavor.tv && has_tv_banner(android) {
        " android:banner=\"@drawable/tv_banner\""
    } else {
        ""
    };
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    out.push_str(&format!(
        "<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\" package=\"{}\" \
         android:versionCode=\"{}\" android:versionName=\"{}\">\n",
        package, stage.version_code, product.version
    ));
    out.push_str(&format!(
        "  <uses-sdk android:minSdkVersion=\"{}\" android:targetSdkVersion=\"{}\" />\n",
        android.min_sdk, stage.target_sdk
    ));
    if flavor.tv {
        out.push_str(
            "  <uses-feature android:name=\"android.software.leanback\" android:required=\"true\" />\n",
        );
        out.push_str(
            "  <uses-feature android:name=\"android.hardware.touchscreen\" android:required=\"false\" />\n",
        );
    }
    if flavor.automotive {
        out.push_str(
            "  <uses-feature android:name=\"android.hardware.type.automotive\" android:required=\"true\" />\n",
        );
    }
    if flavor.wear {
        out.push_str(
            "  <uses-feature android:name=\"android.hardware.type.watch\" android:required=\"true\" />\n",
        );
    }
    out.push_str(&format!(
        "  <application android:label=\"@string/app_name\" android:hasCode=\"{has_code}\"{icon}{banner} />\n"
    ));
    out.push_str("</manifest>\n");
    out
}

/// Wear 清单校验器（T-M7-02 验收）：声明 `android.hardware.type.watch` required=true 且
/// `minSdkVersion` ≥ [`WEAR_MIN_API`]。生成件与输入件都过此门；不满足即拒绝打包。
pub fn validate_wear_manifest(manifest: &str) -> Result<(), String> {
    let has_watch = manifest.split('<').any(|tag| {
        tag.starts_with("uses-feature")
            && tag.contains("android.hardware.type.watch")
            && tag.contains("required=\"true\"")
    });
    if !has_watch {
        return Err(
            "清单缺 `android.hardware.type.watch` required=true（Wear 特性声明）".to_string(),
        );
    }
    let marker = "android:minSdkVersion=\"";
    let start = manifest
        .find(marker)
        .ok_or_else(|| "清单缺 android:minSdkVersion（Wear 最小 API 级别）".to_string())?
        + marker.len();
    let value = manifest[start..].split('"').next().unwrap_or("");
    let min_sdk: u32 = value
        .parse()
        .map_err(|_| format!("minSdkVersion 非整数：{value:?}（须显式给出 API 级别）"))?;
    if min_sdk < WEAR_MIN_API {
        return Err(format!(
            "Wear 清单 minSdkVersion={min_sdk} 低于下限 {WEAR_MIN_API}（Wear OS 2.0）"
        ));
    }
    Ok(())
}

/// 输入 res 里是否存在 TV banner（`drawable*/tv_banner.*`——banner 是 Leanback 的显式资源，
/// 通道与密度桶由 aapt2 编译期决定，这里只看顶层 `drawable*` 目录里是否有 `tv_banner.*`）。
pub(crate) fn has_tv_banner(android: &AndroidInputs) -> bool {
    android.res.iter().any(|root| {
        let Ok(entries) = std::fs::read_dir(root) else {
            return false;
        };
        entries.flatten().any(|dir| {
            dir.file_name().to_string_lossy().starts_with("drawable")
                && std::fs::read_dir(dir.path()).is_ok_and(|files| {
                    files
                        .flatten()
                        .any(|file| file.file_name().to_string_lossy().starts_with("tv_banner."))
                })
        })
    })
}

/// 生成的 `res/`（无 `res` 输入时）：`values/strings.xml` 的 `app_name`。
///
/// 图标是二进制（PNG），不走脚本文本，由 `package()` 拷进 `mipmap-<密度>/`。
pub(crate) fn generated_res(
    product: &ProductInfo,
    android: &AndroidInputs,
    stage: &Stage,
) -> Vec<ScriptFile> {
    if !android.res.is_empty() {
        return Vec::new();
    }
    vec![ScriptFile {
        path: stage.generated_res.join("values/strings.xml"),
        contents: format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n  \
             <string name=\"app_name\">{}</string>\n</resources>\n",
            product.name
        ),
    }]
}

/// 应用 id → `<manifest package>`：Android 要求**合法 Java 包名**，而 PolyPack 的反向域名
/// 标识允许连字符（`com.polypack.pax-notes`，macOS / deb / iOS 均合法），aapt2 会直接拒绝
/// （`not a valid Android package name`）。这里逐段折叠：保留 `[A-Za-z0-9_]`，其余字符 → `_`，
/// 数字开头的段补 `_`；映射结果与原名不同时写进产物 notes（如实披露，不静默改名）。
pub(crate) fn android_package(identifier: &str) -> Result<String, BundleError> {
    let mut segments = Vec::new();
    for segment in identifier.split('.') {
        if segment.is_empty() {
            return Err(unmappable_package(identifier));
        }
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
        segments.push(mapped);
    }
    if segments.len() < 2 {
        return Err(unmappable_package(identifier));
    }
    Ok(segments.join("."))
}

/// 无法映射成 Java 包名（分段数 < 2 或含空段）时的错误。
pub(crate) fn unmappable_package(identifier: &str) -> BundleError {
    BundleError::InvalidInput {
        packager: ANDROID,
        field: "product.identifier",
        value: identifier.to_string(),
        reason: "Android 应用 id 须至少两段（如 `com.example.app`）且不含空段".to_string(),
    }
}

/// mipmap 图标的密度桶（256 → xxxhdpi、128 → xhdpi、48 → mdpi；更小的尺寸不成桶即跳过）。
pub(crate) fn density_bucket(size: Option<u32>) -> Option<&'static str> {
    match size? {
        size if size >= 192 => Some("xxxhdpi"),
        size if size >= 144 => Some("xxhdpi"),
        size if size >= 96 => Some("xhdpi"),
        size if size >= 72 => Some("hdpi"),
        size if size >= 48 => Some("mdpi"),
        _ => None,
    }
}

/// 生成 mipmap 的 PNG 图标与密度桶（仅无 `res` 输入时；取第一枚可成桶的 PNG）。
pub(crate) fn icon_mipmap(
    inputs: &BundleInputs,
    android: &AndroidInputs,
) -> Option<(&'static str, PathBuf)> {
    if !android.res.is_empty() {
        return None;
    }
    inputs
        .icons
        .iter()
        .filter(|icon| icon.kind == IconKind::Png)
        .find_map(|icon| density_bucket(icon.size).map(|bucket| (bucket, icon.path.clone())))
}
