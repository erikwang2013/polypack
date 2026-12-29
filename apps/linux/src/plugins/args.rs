//! `polypack plugin ...` 参数构建与本地索引路径解析/校验（镜像 CLI 标志与缺省值）。
//!
//! 所有输入只接受本地文件/目录：URL 与 `file:` / `http:` 等协议前缀在 UI 层直接拒绝。

use std::path::{Path, PathBuf};

use super::grants::{parse_plugin_spec, valid_new_plugin_id, validate_local_path};
use super::model::{TrustRootRef, TrustSource, parse_credential_ref};

/// CLI `--trust-root` 的缺省档案名（与 `plugin/index/verify.rs` 一致）。
pub const DEFAULT_INDEX_PROFILE: &str = "plugin-index";
/// CLI `--revocations-trust-root` 的缺省档案名。
pub const DEFAULT_REVOCATIONS_PROFILE: &str = "plugin-revocations";
/// CLI `--publisher-key` 的缺省档案名。
pub const DEFAULT_PUBLISHER_PROFILE: &str = "plugin-publisher";

/// 索引 / 吊销 / 信任根的公共表单输入（空字符串 = 用 CLI 缺省）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexInput {
    pub index: String,
    pub index_signature: String,
    pub revocations: String,
    pub revocations_signature: String,
    pub trust_root: String,
    pub revocations_trust_root: String,
    pub state: String,
}

/// `plugin add` 的输入。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddInstallInput {
    pub spec: String,
    pub index: IndexInput,
    pub publisher_key: String,
}

/// 解析后的本地索引相关文件路径（缺省规则与 CLI `resolve_paths` 一致）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexPaths {
    pub index: PathBuf,
    pub index_signature: PathBuf,
    pub revocations: PathBuf,
    pub revocations_signature: PathBuf,
}

/// `polypack plugin new <id> [--dir <path>] [--force]`。
pub fn build_plugin_new_args(
    id: &str,
    dir: Option<&str>,
    force: bool,
) -> Result<Vec<String>, String> {
    let id = id.trim();
    if !valid_new_plugin_id(id) {
        return Err(format!(
            "插件 id 非法：{id:?}（需 kebab-case：小写字母 / 数字 / 连字符，≤64，不能以 - 开头/结尾或含 --）"
        ));
    }
    let mut args = vec!["plugin".to_string(), "new".to_string(), id.to_string()];
    if let Some(dir) = dir.map(str::trim).filter(|dir| !dir.is_empty()) {
        let dir = validate_local_path(dir, "生成目录")?;
        args.push("--dir".to_string());
        args.push(dir);
    }
    if force {
        args.push("--force".to_string());
    }
    Ok(args)
}

/// `polypack plugin check <dir>`。
pub fn build_plugin_check_args(dir: &str) -> Result<Vec<String>, String> {
    let dir = validate_local_path(dir, "插件工程目录")?;
    Ok(vec!["plugin".to_string(), "check".to_string(), dir])
}

/// `polypack plugin digest <wasm>`。
pub fn build_plugin_digest_args(wasm: &str) -> Result<Vec<String>, String> {
    let wasm = validate_local_path(wasm, "wasm 文件")?;
    Ok(vec!["plugin".to_string(), "digest".to_string(), wasm])
}

fn validate_optional_local(input: &str, label: &str) -> Result<String, String> {
    if input.trim().is_empty() {
        return Ok(String::new());
    }
    validate_local_path(input, label)
}

fn validate_credential_arg(
    input: &str,
    label: &str,
    default_profile: &str,
) -> Result<(String, TrustRootRef), String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(format!(
            "请填写{label}凭据引用：env:变量名 / keyring[:条目名] / vault[:条目名]"
        ));
    }
    let parsed = parse_credential_ref(value, default_profile)
        .map_err(|err| format!("{label}凭据引用非法：{err}"))?;
    Ok((value.to_string(), parsed))
}

fn same_trust_key(a: &TrustRootRef, b: &TrustRootRef) -> bool {
    match (&a.source, &b.source) {
        (TrustSource::Env(x), TrustSource::Env(y)) => x == y,
        (TrustSource::Keyring, TrustSource::Keyring) => a.name == b.name,
        (TrustSource::Vault, TrustSource::Vault) => a.name == b.name,
        _ => false,
    }
}

/// 校验并规范化索引输入（只校验格式，不检查文件是否存在）。
pub fn validate_index_input(input: &IndexInput) -> Result<IndexInput, String> {
    let index = validate_local_path(&input.index, "索引路径")?;
    let index_signature = validate_optional_local(&input.index_signature, "索引签名路径")?;
    let revocations = validate_optional_local(&input.revocations, "吊销快照路径")?;
    let revocations_signature =
        validate_optional_local(&input.revocations_signature, "吊销快照签名路径")?;
    let (trust_root, trust_ref) =
        validate_credential_arg(&input.trust_root, "索引信任根", DEFAULT_INDEX_PROFILE)?;
    let (revocations_trust_root, revocations_ref) = validate_credential_arg(
        &input.revocations_trust_root,
        "吊销信任根",
        DEFAULT_REVOCATIONS_PROFILE,
    )?;
    if same_trust_key(&trust_ref, &revocations_ref) {
        return Err(
            "索引信任根与吊销信任根不能使用同一把密钥（需相互独立，否则验签报 E_PLUGIN_0011）"
                .to_string(),
        );
    }
    let state = validate_optional_local(&input.state, "状态目录")?;
    Ok(IndexInput {
        index,
        index_signature,
        revocations,
        revocations_signature,
        trust_root,
        revocations_trust_root,
        state,
    })
}

/// 解析索引路径：目录 → `index.json`；缺省签名 `<path>.asc`；缺省吊销 `revocations.json`。
pub fn resolve_index_paths(input: &IndexInput, base: &Path) -> IndexPaths {
    let raw_index = resolve_against(base, input.index.trim());
    let index = if raw_index.is_dir() {
        raw_index.join("index.json")
    } else {
        raw_index
    };
    let index_base = index
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let index_signature = if input.index_signature.trim().is_empty() {
        with_asc(&index)
    } else {
        resolve_against(base, input.index_signature.trim())
    };
    let revocations = if input.revocations.trim().is_empty() {
        index_base.join("revocations.json")
    } else {
        resolve_against(base, input.revocations.trim())
    };
    let revocations_signature = if input.revocations_signature.trim().is_empty() {
        with_asc(&revocations)
    } else {
        resolve_against(base, input.revocations_signature.trim())
    };
    IndexPaths {
        index,
        index_signature,
        revocations,
        revocations_signature,
    }
}

fn resolve_against(base: &Path, value: &str) -> PathBuf {
    let path = Path::new(value);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn with_asc(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".asc");
    path.with_file_name(name)
}

/// 校验索引输入并检查四个本地文件都存在；缺文件时给出具体路径错误。
pub fn check_index_files(input: &IndexInput, base: &Path) -> Result<IndexPaths, String> {
    let normalized = validate_index_input(input)?;
    let paths = resolve_index_paths(&normalized, base);
    let checks = [
        (&paths.index, "索引文件"),
        (&paths.index_signature, "索引签名文件"),
        (&paths.revocations, "吊销快照文件"),
        (&paths.revocations_signature, "吊销快照签名文件"),
    ];
    for (path, label) in checks {
        if !path.is_file() {
            return Err(format!("缺少{label}：{}（只支持本地文件）", path.display()));
        }
    }
    Ok(paths)
}

fn push_index_flags(args: &mut Vec<String>, index: &IndexInput) {
    args.push("--index".to_string());
    args.push(index.index.clone());
    if !index.index_signature.is_empty() {
        args.push("--index-signature".to_string());
        args.push(index.index_signature.clone());
    }
    if !index.revocations.is_empty() {
        args.push("--revocations".to_string());
        args.push(index.revocations.clone());
    }
    if !index.revocations_signature.is_empty() {
        args.push("--revocations-signature".to_string());
        args.push(index.revocations_signature.clone());
    }
    args.push("--trust-root".to_string());
    args.push(index.trust_root.clone());
    args.push("--revocations-trust-root".to_string());
    args.push(index.revocations_trust_root.clone());
    if !index.state.is_empty() {
        args.push("--state".to_string());
        args.push(index.state.clone());
    }
}

/// `polypack plugin add <spec> --index ... --publisher-key ...`。
pub fn build_plugin_add_args(input: &AddInstallInput) -> Result<Vec<String>, String> {
    let (id, version) = parse_plugin_spec(&input.spec)?;
    let spec = match version {
        Some(version) => format!("{id}@{version}"),
        None => id,
    };
    let index = validate_index_input(&input.index)?;
    let (publisher_key, _) = validate_credential_arg(
        &input.publisher_key,
        "发布者公钥",
        DEFAULT_PUBLISHER_PROFILE,
    )?;
    let mut args = vec!["plugin".to_string(), "add".to_string(), spec];
    push_index_flags(&mut args, &index);
    args.push("--publisher-key".to_string());
    args.push(publisher_key);
    Ok(args)
}

/// `polypack plugin search <query> --index ...`（空查询列出全部）。
pub fn build_plugin_search_args(query: &str, index: &IndexInput) -> Result<Vec<String>, String> {
    let index = validate_index_input(index)?;
    let mut args = vec![
        "plugin".to_string(),
        "search".to_string(),
        query.trim().to_string(),
    ];
    push_index_flags(&mut args, &index);
    Ok(args)
}
