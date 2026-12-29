//! `polypack bridge` 参数构造与边界校验（与 CLI 标志逐字对齐；不含 `--json`）。

/// `bridge aar --min-sdk` 默认值（与 `polypack_core::bridge::aar::DEFAULT_MIN_SDK` 一致）。
pub const DEFAULT_MIN_SDK: u32 = 24;
/// `bridge generate --lang` 已接入出口。
pub const LANGUAGES: [&str; 3] = ["kotlin", "swift", "napi"];
/// Android ABI 目录名（固定顺序）。
pub const ANDROID_ABIS: [&str; 4] = ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"];
/// `bridge aar` 缺省 ABI。
pub const DEFAULT_AAR_ABIS: [&str; 2] = ["arm64-v8a", "x86_64"];
/// HarmonyOS ABI 目录名（固定顺序）。
pub const OHOS_ABIS: [&str; 3] = ["arm64-v8a", "armeabi-v7a", "x86_64"];
/// `bridge ohos` 缺省 ABI。
pub const DEFAULT_OHOS_ABIS: [&str; 1] = ["arm64-v8a"];
/// 构建 profile 取值。
pub const PROFILES: [&str; 2] = ["local", "ci"];

const ANDROID_ABI_TRIPLES: [(&str, &str); 4] = [
    ("arm64-v8a", "aarch64-linux-android"),
    ("armeabi-v7a", "armv7-linux-androideabi"),
    ("x86_64", "x86_64-linux-android"),
    ("x86", "i686-linux-android"),
];
const OHOS_ABI_TRIPLES: [(&str, &str); 3] = [
    ("arm64-v8a", "aarch64-unknown-linux-ohos"),
    ("armeabi-v7a", "armv7-unknown-linux-ohos"),
    ("x86_64", "x86_64-unknown-linux-ohos"),
];

/// `bridge aar` 表单输入。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AarInput {
    pub config: String,
    pub abis: Vec<String>,
    pub min_sdk: String,
    pub out: String,
    pub kotlin: bool,
    pub profile: String,
    pub no_cache: bool,
}

/// `bridge wasm` 表单输入。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WasmInput {
    pub config: String,
    pub out: String,
    pub profile: String,
    pub no_cache: bool,
}

fn check_local_path(input: &str, label: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(format!("请填写{label}"));
    }
    if value.contains("://") {
        return Err(format!("{label}只接受本地路径，不接受 URL：{value}"));
    }
    if let Some(colon) = value.find(':') {
        let prefix = &value[..colon];
        let scheme_like = !prefix.is_empty()
            && !prefix.contains('/')
            && prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        if scheme_like {
            return Err(format!("{label}只接受本地路径，不接受协议前缀 {prefix}:"));
        }
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{label}含控制字符"));
    }
    Ok(value.to_string())
}

fn optional_local_path(input: &str, label: &str) -> Result<Option<String>, String> {
    if input.trim().is_empty() {
        return Ok(None);
    }
    check_local_path(input, label).map(Some)
}

fn normalize_profile(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok("local".to_string());
    }
    if PROFILES.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(format!("profile 只能是 local 或 ci：{value}"))
    }
}

fn resolve_lang(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if LANGUAGES.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(format!(
            "未知的绑定语言：{value}（可选 kotlin / swift / napi）"
        ))
    }
}

fn resolve_abi(
    raw: &str,
    table: &[(&str, &str)],
    choices: &[&str],
    label: &str,
) -> Result<String, String> {
    let value = raw.trim();
    if let Some((dir, _)) = table
        .iter()
        .find(|(dir, triple)| *dir == value || *triple == value)
    {
        return Ok((*dir).to_string());
    }
    Err(format!(
        "未知的 {label} ABI：{value}（可选 {}）",
        choices.join(" / ")
    ))
}

fn dedup_push(out: &mut Vec<String>, value: String) {
    if !out.contains(&value) {
        out.push(value);
    }
}

/// 构造 `bridge generate` 参数：`--config`、重复 `--lang`、`--cache`、`--dry-run`。
pub fn build_generate_args(
    config: &str,
    langs: &[String],
    dry_run: bool,
    cache: bool,
) -> Result<Vec<String>, String> {
    let config = check_local_path(config, "工程配置路径")?;
    if langs.is_empty() {
        return Err("至少选择一种绑定语言（kotlin / swift / napi）".to_string());
    }
    let mut normalized = Vec::new();
    for lang in langs {
        dedup_push(&mut normalized, resolve_lang(lang)?);
    }
    let mut args = vec![
        "bridge".to_string(),
        "generate".to_string(),
        "--config".to_string(),
        config,
    ];
    for lang in normalized {
        args.push("--lang".to_string());
        args.push(lang);
    }
    if cache {
        args.push("--cache".to_string());
    }
    if dry_run {
        args.push("--dry-run".to_string());
    }
    Ok(args)
}

/// 构造 `bridge aar` 参数：`--config`、重复 `--abi`、`--min-sdk`、`--out`、`--kotlin`、
/// `--profile`、`--no-cache`。
pub fn build_aar_args(input: &AarInput) -> Result<Vec<String>, String> {
    let config = check_local_path(&input.config, "工程配置路径")?;
    let abi_pool: Vec<String> = if input.abis.is_empty() {
        DEFAULT_AAR_ABIS
            .iter()
            .map(|abi| (*abi).to_string())
            .collect()
    } else {
        input.abis.clone()
    };
    let mut abis = Vec::new();
    for raw in &abi_pool {
        dedup_push(
            &mut abis,
            resolve_abi(raw, &ANDROID_ABI_TRIPLES, &ANDROID_ABIS, "Android")?,
        );
    }
    let min_sdk = if input.min_sdk.trim().is_empty() {
        DEFAULT_MIN_SDK
    } else {
        let parsed: u32 = input
            .min_sdk
            .trim()
            .parse()
            .map_err(|_| format!("minSdk 必须为正整数：{}", input.min_sdk.trim()))?;
        if parsed == 0 {
            return Err("minSdk 必须为正整数（≥ 1）".to_string());
        }
        parsed
    };
    let out = optional_local_path(&input.out, "输出路径")?;
    let profile = normalize_profile(&input.profile)?;

    let mut args = vec![
        "bridge".to_string(),
        "aar".to_string(),
        "--config".to_string(),
        config,
    ];
    for abi in abis {
        args.push("--abi".to_string());
        args.push(abi);
    }
    args.push("--min-sdk".to_string());
    args.push(min_sdk.to_string());
    if let Some(out) = out {
        args.push("--out".to_string());
        args.push(out);
    }
    if input.kotlin {
        args.push("--kotlin".to_string());
    }
    args.push("--profile".to_string());
    args.push(profile);
    if input.no_cache {
        args.push("--no-cache".to_string());
    }
    Ok(args)
}

/// 构造 `bridge ohos` 参数：`--config`、重复 `--abi`。
pub fn build_ohos_args(config: &str, abis: &[String]) -> Result<Vec<String>, String> {
    let config = check_local_path(config, "工程配置路径")?;
    let abi_pool: Vec<String> = if abis.is_empty() {
        DEFAULT_OHOS_ABIS
            .iter()
            .map(|abi| (*abi).to_string())
            .collect()
    } else {
        abis.to_vec()
    };
    let mut normalized = Vec::new();
    for raw in &abi_pool {
        dedup_push(
            &mut normalized,
            resolve_abi(raw, &OHOS_ABI_TRIPLES, &OHOS_ABIS, "HarmonyOS")?,
        );
    }
    let mut args = vec![
        "bridge".to_string(),
        "ohos".to_string(),
        "--config".to_string(),
        config,
    ];
    for abi in normalized {
        args.push("--abi".to_string());
        args.push(abi);
    }
    Ok(args)
}

/// 构造 `bridge wasm` 参数：`--config`、`--out`、`--profile`、`--no-cache`。
pub fn build_wasm_args(input: &WasmInput) -> Result<Vec<String>, String> {
    let config = check_local_path(&input.config, "工程配置路径")?;
    let out = optional_local_path(&input.out, "输出目录")?;
    let profile = normalize_profile(&input.profile)?;
    let mut args = vec![
        "bridge".to_string(),
        "wasm".to_string(),
        "--config".to_string(),
        config,
    ];
    if let Some(out) = out {
        args.push("--out".to_string());
        args.push(out);
    }
    args.push("--profile".to_string());
    args.push(profile);
    if input.no_cache {
        args.push("--no-cache".to_string());
    }
    Ok(args)
}
