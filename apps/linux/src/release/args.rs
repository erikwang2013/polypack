//! 仓库发布与 OTA 更新参数构造：只产 argv 向量（不拼 shell）；凭据只传引用，不经 argv 传值。

use std::path::PathBuf;

use crate::targets::TargetsCatalog;

/// CLI 仓库发布支持的产物格式（`RepoKind::from_format`）。
pub const REPO_FORMATS: [&str; 4] = ["deb", "rpm", "pkg", "pkgsrc"];

/// 产物格式是否可走仓库发布（deb / rpm / pkg / pkgsrc）。
pub fn is_repo_format(format: &str) -> bool {
    let format = format.trim().to_ascii_lowercase();
    REPO_FORMATS.contains(&format.as_str())
}

/// 发布目标候选：目录格式 / 宿主提示，便于界面勾选。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoTargetChoice {
    pub id: String,
    pub format: String,
    pub hosts: Vec<String>,
    pub declared: bool,
}

impl RepoTargetChoice {
    /// `deb · linux` 形式的紧凑提示；格式未知时为空。
    pub fn hint(&self) -> String {
        match (self.format.trim().is_empty(), self.hosts.is_empty()) {
            (true, _) => String::new(),
            (false, true) => self.format.clone(),
            (false, false) => format!("{} · {}", self.format, self.hosts.join("/")),
        }
    }
}

/// 发布目标勾选列表：工程声明目标优先（目录已知时仅保留仓库格式），再补目录内仓库目标。
pub fn repo_target_choices(
    catalog: Option<&TargetsCatalog>,
    declared: &[String],
) -> Vec<RepoTargetChoice> {
    let mut out: Vec<RepoTargetChoice> = Vec::new();
    let mut push = |choice: RepoTargetChoice| {
        if !out.iter().any(|existing| existing.id == choice.id) {
            out.push(choice);
        }
    };
    for id in declared {
        let id = id.trim();
        if id.is_empty() {
            continue;
        }
        match catalog.and_then(|catalog| catalog.targets.iter().find(|info| info.id == id)) {
            Some(info) => {
                if is_repo_format(&info.format) {
                    push(RepoTargetChoice {
                        id: id.to_string(),
                        format: info.format.clone(),
                        hosts: info.hosts.clone(),
                        declared: true,
                    });
                }
            }
            None => push(RepoTargetChoice {
                id: id.to_string(),
                format: String::new(),
                hosts: Vec::new(),
                declared: true,
            }),
        }
    }
    if let Some(catalog) = catalog {
        for info in &catalog.targets {
            if is_repo_format(&info.format) {
                push(RepoTargetChoice {
                    id: info.id.clone(),
                    format: info.format.clone(),
                    hosts: info.hosts.clone(),
                    declared: false,
                });
            }
        }
    }
    out
}

fn push_opt(args: &mut Vec<String>, flag: &str, value: &str) {
    let value = value.trim();
    if !value.is_empty() {
        args.push(flag.to_string());
        args.push(value.to_string());
    }
}

/// `polypack release` 非机密输入（`--since` 故意不提供：当前模式返回 E_PLAN_0002）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseArgsInput {
    pub config: PathBuf,
    pub targets: Vec<String>,
    pub repo: String,
    pub global_credential: String,
    /// `(目标, 引用)` 生成 `TARGET=REF` 覆盖。
    pub target_credentials: Vec<(String, String)>,
    pub dry_run: bool,
    pub changed: bool,
}

/// 构造 `release` 参数（不含 `--json`，由 sidecar 追加）。
pub fn build_release_args(input: &ReleaseArgsInput) -> Vec<String> {
    let mut args = vec!["release".to_string()];
    args.push("--config".to_string());
    args.push(input.config.display().to_string());
    for target in &input.targets {
        let target = target.trim();
        if !target.is_empty() {
            args.push("--target".to_string());
            args.push(target.to_string());
        }
    }
    push_opt(&mut args, "--repo", &input.repo);
    let global = input.global_credential.trim();
    if !global.is_empty() {
        args.push("--credential".to_string());
        args.push(global.to_string());
    }
    for (target, reference) in &input.target_credentials {
        let target = target.trim();
        let reference = reference.trim();
        if !target.is_empty() && !reference.is_empty() {
            args.push("--credential".to_string());
            args.push(format!("{target}={reference}"));
        }
    }
    if input.dry_run {
        args.push("--dry-run".to_string());
    }
    if input.changed {
        args.push("--changed".to_string());
    }
    args
}

/// `polypack update manifest` 输入（空字符串字段不下发，由 CLI 用缺省值）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateManifestInput {
    pub channel: String,
    pub version: String,
    pub notes: String,
    pub base_url: String,
    pub platform: String,
    pub arch: String,
    pub package_dir: PathBuf,
    pub artifact: String,
    pub artifact_signature: String,
    pub output: String,
    pub credential: String,
    pub pub_date: String,
}

/// 构造 `update manifest` 参数（必需项始终下发，让 CLI 报稳定错误码）。
pub fn build_update_manifest_args(input: &UpdateManifestInput) -> Vec<String> {
    let mut args = vec![
        "update".to_string(),
        "manifest".to_string(),
        "--channel".to_string(),
        input.channel.trim().to_string(),
        "--version".to_string(),
        input.version.trim().to_string(),
    ];
    push_opt(&mut args, "--notes", &input.notes);
    args.push("--base-url".to_string());
    args.push(input.base_url.trim().to_string());
    args.push("--platform".to_string());
    args.push(input.platform.trim().to_string());
    args.push("--arch".to_string());
    args.push(input.arch.trim().to_string());
    args.push("--package-dir".to_string());
    args.push(input.package_dir.display().to_string());
    push_opt(&mut args, "--artifact", &input.artifact);
    push_opt(&mut args, "--artifact-signature", &input.artifact_signature);
    push_opt(&mut args, "--output", &input.output);
    push_opt(&mut args, "--credential", &input.credential);
    push_opt(&mut args, "--pub-date", &input.pub_date);
    args
}

/// `polypack update check` 输入。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateCheckInput {
    pub manifest: PathBuf,
    pub signature: String,
    pub trust_root: String,
}

/// 构造 `update check` 参数。
pub fn build_update_check_args(input: &UpdateCheckInput) -> Vec<String> {
    let mut args = vec![
        "update".to_string(),
        "check".to_string(),
        "--manifest".to_string(),
        input.manifest.display().to_string(),
    ];
    push_opt(&mut args, "--signature", &input.signature);
    push_opt(&mut args, "--trust-root", &input.trust_root);
    args
}
