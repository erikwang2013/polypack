//! `polypack publish` 参数构造：只产 argv 向量（不拼 shell）；凭据只传 `env:引用`。

use std::path::{Path, PathBuf};

/// 提审材料来源（与 CLI `--materials` / `--metadata-dir` 互斥口径一致）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MaterialsMode {
    /// 不带材料。
    #[default]
    None,
    /// 版本化目录 `store/metadata`（CLI 拼 `<root>/<platform>/<locale>.toml`）。
    MetadataDir { root: PathBuf, locale: String },
    /// 旧单文件 JSON。
    MaterialsFile { path: PathBuf },
}

/// 一次发布调用（dry-run / 提交共用）的非机密输入。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishArgsInput {
    pub config: PathBuf,
    pub target: String,
    pub channel: String,
    pub appid: String,
    pub version: String,
    pub description: String,
    pub package: Option<PathBuf>,
    /// 已解析的凭据引用变量名（如 `POLYPACK_WECHAT_CRED`），值不进 argv。
    pub credential_env: Option<String>,
    pub materials: MaterialsMode,
    pub api_base: Option<String>,
    pub dry_run: bool,
}

/// 凭据引用写法（CLI `--credential` 仅接受该形态）。
pub fn credential_ref(env_var: &str) -> String {
    format!("env:{}", env_var.trim())
}

fn push_opt(args: &mut Vec<String>, flag: &str, value: Option<&str>) {
    if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
        args.push(flag.to_string());
        args.push(value.to_string());
    }
}

/// 构造 `publish` 参数（不含 `--json`，由 sidecar 追加）。
pub fn build_publish_args(input: &PublishArgsInput) -> Vec<String> {
    let mut args = vec!["publish".to_string()];
    args.push("--config".to_string());
    args.push(input.config.display().to_string());
    args.push("--target".to_string());
    args.push(input.target.trim().to_string());
    push_opt(&mut args, "--channel", Some(&input.channel));
    args.push("--appid".to_string());
    args.push(input.appid.trim().to_string());
    args.push("--version".to_string());
    args.push(input.version.trim().to_string());
    push_opt(&mut args, "--description", Some(&input.description));
    if let Some(package) = &input.package {
        push_opt(&mut args, "--package", Some(&package.display().to_string()));
    }
    if let Some(env_var) = &input.credential_env {
        let env_var = env_var.trim();
        if !env_var.is_empty() {
            args.push("--credential".to_string());
            args.push(credential_ref(env_var));
        }
    }
    match &input.materials {
        MaterialsMode::None => {}
        MaterialsMode::MetadataDir { root, locale } => {
            args.push("--metadata-dir".to_string());
            args.push(root.display().to_string());
            push_opt(&mut args, "--metadata-locale", Some(locale));
        }
        MaterialsMode::MaterialsFile { path } => {
            args.push("--materials".to_string());
            args.push(path.display().to_string());
        }
    }
    push_opt(&mut args, "--api-base", input.api_base.as_deref());
    if input.dry_run {
        args.push("--dry-run".to_string());
    }
    args
}

/// 构造 `publish --check-metadata` 参数（不解析产物 / 凭据，不触网）。
pub fn build_check_metadata_args(
    config: &Path,
    channel: &str,
    metadata_root: &Path,
) -> Vec<String> {
    let channel = channel.trim();
    vec![
        "publish".to_string(),
        "--config".to_string(),
        config.display().to_string(),
        "--check-metadata".to_string(),
        "--channel".to_string(),
        channel.to_string(),
        "--metadata-dir".to_string(),
        metadata_root.display().to_string(),
    ]
}
