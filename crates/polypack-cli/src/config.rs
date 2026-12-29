//! `polypack config validate`：校验 `polypack.toml` 并输出目标可达性（共享契约 §4.5）。
//!
//! `--json` 恒输出单行 `config_validate` 事件（解析失败 / 工作区错误亦然）；退出码 0 = 合法、1 = 不合法。

use std::path::{Path, PathBuf};

use polypack_core::{Diagnostic, PolypackConfig, Profile, Project, codes};
use polypack_targets::{Host, Registry, SpecError, TargetRequest, current_host};

/// `polypack config` 的参数。
#[derive(Debug, clap::Args)]
pub struct Args {
    /// 子命令。
    #[command(subcommand)]
    pub command: Command,
}

/// `polypack config` 子命令集合。
#[derive(Debug, clap::Subcommand)]
pub enum Command {
    /// 校验 polypack.toml：字段 / 语义规则与目标可达性。
    Validate(ValidateArgs),
}

/// `polypack config validate` 的参数。
#[derive(Debug, clap::Args)]
pub struct ValidateArgs {
    /// 配置文件路径。
    #[arg(long, default_value = "polypack.toml")]
    pub config: PathBuf,
}

/// 校验配置并输出报告；合法退出 0，不合法退出 1。
pub fn run(args: &Args, json: bool) -> Result<i32, Diagnostic> {
    match &args.command {
        Command::Validate(validate) => run_validate(validate, json),
    }
}

/// 校验结果汇总（解析失败时 package 为空、targets 为空）。
struct Inspection {
    package_name: String,
    package_version: String,
    targets: Vec<serde_json::Value>,
    errors: Vec<Diagnostic>,
    /// 工作区根配置的成员清单（`None` = 单应用配置，JSON 中省略该字段）。
    workspace: Option<Vec<serde_json::Value>>,
}

impl Inspection {
    fn error(diagnostic: Diagnostic) -> Self {
        Self {
            package_name: String::new(),
            package_version: String::new(),
            targets: Vec::new(),
            errors: vec![diagnostic],
            workspace: None,
        }
    }
}

fn run_validate(args: &ValidateArgs, json: bool) -> Result<i32, Diagnostic> {
    let config_path = absolute_path(&args.config);
    let inspection = if is_workspace_root(&config_path) {
        inspect_workspace(&config_path)
    } else {
        match crate::project::load(&config_path) {
            Ok(project) => inspect(&project),
            Err(diagnostic) => Inspection::error(diagnostic),
        }
    };
    let valid = inspection.errors.is_empty();
    if json {
        let mut report = serde_json::json!({
            "event": "config_validate",
            "valid": valid,
            "config": config_path.display().to_string(),
            "package": {
                "name": inspection.package_name.as_str(),
                "version": inspection.package_version.as_str(),
            },
            "targets": inspection.targets,
            "errors": inspection.errors.iter().map(error_json).collect::<Vec<_>>(),
        });
        if let Some(members) = &inspection.workspace {
            report["workspace"] = serde_json::json!({ "members": members });
        }
        println!(
            "{}",
            serde_json::to_string(&report).expect("config validate 报告可序列化")
        );
        if !valid {
            for error in &inspection.errors {
                eprintln!("{error}");
            }
        }
    } else {
        print_human(&config_path, valid, &inspection);
    }
    Ok(i32::from(!valid))
}

/// 工作区根配置判定：顶层有 `[workspace]` 表且没有 `[package]` 表。
fn is_workspace_root(config_path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(config_path) else {
        return false;
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };
    let Some(table) = value.as_table() else {
        return false;
    };
    table.get("workspace").is_some_and(toml::Value::is_table) && !table.contains_key("package")
}

/// 按工作区根语义校验（成员发现与成员配置校验复用 `polypack_core::workspace`）。
fn inspect_workspace(config_path: &Path) -> Inspection {
    match polypack_core::workspace::discover(config_path) {
        Ok(workspace) => Inspection {
            package_name: String::new(),
            package_version: String::new(),
            targets: Vec::new(),
            errors: Vec::new(),
            workspace: Some(
                workspace
                    .apps
                    .iter()
                    .map(|app| {
                        serde_json::json!({
                            "id": app.id,
                            "path": app.project.root.display().to_string(),
                        })
                    })
                    .collect(),
            ),
        },
        Err(diagnostic) => Inspection {
            workspace: Some(Vec::new()),
            ..Inspection::error(diagnostic)
        },
    }
}

/// 对已解析配置做目标可达性与语义规则检查。
fn inspect(project: &Project) -> Inspection {
    let config = &project.config;
    let mut errors = Vec::new();

    validate_semantics(config, &mut errors);

    // T-M8-03：签名与信任根必须成对配置；未知目标会跳过 to_job，故这里显式校验。
    let mut plugins_pairable = true;
    for plugin in &config.plugins {
        if plugin.signature.is_some() != plugin.trust_root.is_some() {
            plugins_pairable = false;
            errors.push(
                Diagnostic::error(
                    codes::E_PLUGIN_0008,
                    format!("插件 {} 的 signature / trust_root 必须成对配置", plugin.id),
                )
                .with_hint(
                    "signature 指向分离签名文件（相对工程根），trust_root 是公钥的 CredentialRef\
                     （keyring / vault / env）",
                ),
            );
        }
    }

    // 统一 provider 注册表一次装配：插件加载失败时不误报目标格式不受支持。
    let provider_registry = if plugins_pairable {
        match crate::providers::registry(project) {
            Ok(registry) => Some(registry),
            Err(diagnostic) => {
                errors.push(diagnostic);
                None
            }
        }
    } else {
        None
    };
    let registry = match provider_registry.as_ref() {
        Some(providers) => match Registry::from_specs(providers.specs()) {
            Ok(registry) => registry,
            Err(err) => {
                errors.push(Diagnostic::error(
                    codes::E_TGT_0003,
                    format!("目标声明非法：{err}"),
                ));
                Registry::builtin()
            }
        },
        None => Registry::builtin(),
    };
    let hosts: Vec<Host> = current_host().into_iter().collect();
    let mut targets = Vec::new();
    let mut all_known = true;
    for (id, section) in &config.targets {
        let mut entry = serde_json::json!({
            "id": id,
            "reachable": false,
        });
        // 每个声明的 [targets.*] 都校验 format（含不可达 / 未知目标）。
        if let Some(value) = section.get("format") {
            match value.as_str() {
                Some(format) if !format.trim().is_empty() => {
                    if let Some(providers) = &provider_registry
                        && registry.get(id).is_some()
                        && providers.get(id, format).is_none()
                    {
                        errors.push(
                            Diagnostic::error(
                                codes::E_TGT_0003,
                                format!("目标 {id} 不支持格式 {format}"),
                            )
                            .with_hint(
                                "用 polypack targets 查看目标与格式矩阵，或核对 [targets.<id>].format",
                            ),
                        );
                    }
                }
                Some(_) => errors.push(
                    Diagnostic::error(
                        codes::E_TGT_0003,
                        format!("[targets.{id}].format 必须是字符串且非空"),
                    )
                    .with_hint("写成 format = \"deb\" 这样的字面量；可选值见 polypack targets"),
                ),
                None => errors.push(
                    Diagnostic::error(
                        codes::E_TGT_0003,
                        format!(
                            "[targets.{id}].format 必须是字符串（当前是 {}）",
                            value.type_str()
                        ),
                    )
                    .with_hint("写成 format = \"deb\" 这样的字面量；可选值见 polypack targets"),
                ),
            }
        }
        if registry.get(id).is_none() {
            all_known = false;
            errors.push(
                Diagnostic::error(
                    codes::E_TGT_0001,
                    format!("polypack.toml 声明了未知目标: {id}"),
                )
                .with_hint("核对 [targets.*] 段的目标 id，或升级 polypack 以支持该目标"),
            );
            entry["reason"] = serde_json::json!("目标不存在");
        } else {
            match registry.resolve_all(&TargetRequest::Explicit(vec![id.clone()]), &hosts, false) {
                Ok(_) => entry["reachable"] = serde_json::json!(true),
                Err(SpecError::Unreachable(_, reason)) => {
                    entry["reason"] = serde_json::json!(reason);
                }
                Err(err) => entry["reason"] = serde_json::json!(err.to_string()),
            }
        }
        targets.push(entry);
    }
    // 未知目标已逐条报过；仅在全部目标已知时跑 to_job，避免同一未知目标重复报错。
    if all_known
        && let Err(err) = config.to_job(&registry, &TargetRequest::All, Profile::Local, &hosts)
    {
        let diagnostic = err.diagnostic;
        if !errors.iter().any(|existing| {
            existing.code == diagnostic.code && existing.message == diagnostic.message
        }) {
            errors.push(diagnostic);
        }
    }
    Inspection {
        package_name: config.package.name.clone(),
        package_version: config.package.version.clone(),
        targets,
        errors,
        workspace: None,
    }
}

/// 配置字段语义校验（package 身份 / ui / core）；统一 `E_CFG_0002`。
fn validate_semantics(config: &PolypackConfig, errors: &mut Vec<Diagnostic>) {
    let product = crate::package::product_info(&config.package);
    if let Err(err) = product.validate("config") {
        errors.push(
            Diagnostic::error(codes::E_CFG_0002, format!("polypack.toml 字段非法：{err}")).with_hint(
                err.hint().unwrap_or(
                    "核对 [package].name 与 [package].version：名称仅允许字母数字与有限标点，版本须为 主.次.补丁",
                ),
            ),
        );
    }
    const FRAMEWORKS: &[&str] = &["react", "swiftui", "vanilla"];
    if !FRAMEWORKS.contains(&config.ui.framework.as_str()) {
        errors.push(
            Diagnostic::error(
                codes::E_CFG_0002,
                format!(
                    "polypack.toml 字段非法：[ui].framework = {:?} 不受支持（可用值: {}）",
                    config.ui.framework,
                    FRAMEWORKS.join(", ")
                ),
            )
            .with_hint("把 framework 设为受支持的界面框架之一"),
        );
    }
    if config.ui.entry.trim().is_empty() {
        errors.push(
            Diagnostic::error(
                codes::E_CFG_0002,
                "polypack.toml 字段非法：[ui].entry 不能为空",
            )
            .with_hint("填写 UI 入口文件路径，如 ui/index.html"),
        );
    }
    if config.core.crate_path.trim().is_empty() {
        errors.push(
            Diagnostic::error(
                codes::E_CFG_0002,
                "polypack.toml 字段非法：[core].crate 不能为空",
            )
            .with_hint("填写 Rust 核心 crate 路径，如 core"),
        );
    }
}

fn error_json(error: &Diagnostic) -> serde_json::Value {
    let mut value = serde_json::json!({
        "code": error.code.as_str(),
        "message": error.message.as_str(),
    });
    if let Some(hint) = &error.hint {
        value["hint"] = serde_json::json!(hint.as_str());
    }
    value
}

fn print_human(config_path: &Path, valid: bool, inspection: &Inspection) {
    println!("polypack config validate — {}", config_path.display());
    println!("  配置: {}", if valid { "合法" } else { "不合法" });
    if let Some(members) = &inspection.workspace {
        let ids: Vec<&str> = members
            .iter()
            .filter_map(|member| member["id"].as_str())
            .collect();
        println!("  工作区成员: {}", ids.join(", "));
    } else {
        println!(
            "  包: {} {}",
            inspection.package_name, inspection.package_version
        );
    }
    for target in &inspection.targets {
        let id = target["id"].as_str().unwrap_or("");
        match target["reachable"].as_bool() {
            Some(true) => println!("  目标 {id}: 可达"),
            _ => println!(
                "  目标 {id}: 不可达（{}）",
                target["reason"].as_str().unwrap_or("未知原因")
            ),
        }
    }
    for error in &inspection.errors {
        println!("  {error}");
    }
}

/// 配置绝对路径：存在时取规范路径，否则按 cwd 拼接相对路径。
fn absolute_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| match path.is_absolute() {
        true => path.to_path_buf(),
        false => std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path),
    })
}
