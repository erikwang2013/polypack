//! `polypack verify` 入口与编排：参数、单应用 / 工作区选择、可复现比对入口。
use super::*;

/// `polypack verify` 的参数。
#[derive(Debug, clap::Args)]
pub struct Args {
    /// 工程配置路径。
    #[arg(long, default_value = "polypack.toml")]
    pub config: PathBuf,
    /// 校验工作区根 `[workspace]` 声明的全部成员应用（按声明序）。
    #[arg(long, conflicts_with = "app")]
    pub workspace: bool,
    /// 只校验工作区中的指定成员应用（id = 成员目录名）。
    #[arg(long, value_name = "ID", conflicts_with = "workspace")]
    pub app: Option<String>,
    /// 可复现比对：同一输入二跑，逐产物比 SRI 摘要（T-M2-06）；缺省跑目标声明的校验器。
    #[arg(long)]
    pub reproducible: bool,
    /// 目标 id（可重复；缺省 = 当前宿主可达的全部已声明目标）。
    #[arg(long = "target", value_name = "ID")]
    pub targets: Vec<String>,
    /// 全部目标都按环境槽跳过时仍以 0 退出（CI 用；跳过原因照常逐条打印，
    /// job summary 据告警如实列出；默认行为不变——全跳过是假绿，报 E_VERIFY_0002）。
    #[arg(long)]
    pub allow_skipped: bool,
    /// 为有暂存产物的目标生成 SPDX 2.3 / CycloneDX 1.5 / in-toto provenance 三件套，
    /// 落在 `<root>/.polypack/sbom/<target>/`（T-M9-01/02/03；不联网、不声明 SLSA 认证）。
    #[arg(long)]
    pub sbom: bool,
}

/// 执行 `polypack verify`；返回进程退出码。
///
/// 选择器：`--workspace` 按声明序校验全部成员；`--app <id>` 只校验一个成员；
/// 两者都不给时走单应用路径，行为不变。
pub fn run(args: &Args, json: bool) -> Result<i32, Diagnostic> {
    for project in selected_projects(args)? {
        run_project(&project, args, json)?;
    }
    Ok(0)
}

/// 选择校验作用域：单应用 = 装载根配置；`--app` / `--workspace` = 工作区成员
/// （保留成员的 root / 状态根上下文，绝不退化成成员根上的单应用）。
pub(crate) fn selected_projects(args: &Args) -> Result<Vec<Project>, Diagnostic> {
    if !args.workspace && args.app.is_none() {
        return Ok(vec![project::load(&args.config)?]);
    }
    let workspace = polypack_core::workspace::discover(&args.config)?;
    // `select` 只给成员引用：按值复制四字段，保留 root / 工作区根 / app id 上下文。
    Ok(workspace
        .select(args.app.as_deref())?
        .into_iter()
        .map(|app| Project {
            root: app.project.root.clone(),
            config: app.project.config.clone(),
            workspace_root: app.project.workspace_root.clone(),
            app_id: app.project.app_id.clone(),
        })
        .collect())
}

/// 单个项目（单应用或工作区成员）的校验；成员状态目录随 `Project` 上下文隔离。
pub(crate) fn run_project(project: &Project, args: &Args, json: bool) -> Result<i32, Diagnostic> {
    // T-M8-05：目标表与 `polypack build` 同源（官方目标 + `[[plugins]]` 插件）。
    let registry = crate::providers::target_registry(project)?;
    let Some(host) = current_host() else {
        return Err(Diagnostic::error(
            codes::E_VERIFY_0002,
            "无法识别本机宿主：校验只对本机宿主目标成立（交叉目标的校验走远程农场，T-M2-13）",
        ));
    };
    let hosts = vec![host];
    let request = if args.targets.is_empty() || args.targets.iter().any(|id| id == "all") {
        TargetRequest::All
    } else {
        TargetRequest::Explicit(args.targets.clone())
    };
    let job = project
        .config
        .to_job(&registry, &request, Profile::Local, &hosts)
        .map_err(|err| err.diagnostic)?;

    let mut events = project::sink(json);
    if !args.reproducible {
        // 声明校验器通路（`polypack build` 的 verify 阶段同源实现）
        let verified = verify_targets(project, &job.targets, host, events.as_mut())?;
        let documented = if args.sbom {
            generate_sboms(project, &job, host, events.as_mut())?
        } else {
            0
        };
        if verified + documented == 0 {
            if args.allow_skipped {
                warning(
                    events.as_mut(),
                    &format!(
                        "{} 个入选目标都按环境槽 SKIP-with-print（--allow-skipped：不硬红，\
                         跳过原因见上；CI 须在 job summary 如实列出 SKIP）",
                        job.targets.len()
                    ),
                );
                return Ok(0);
            }
            let message = if args.sbom {
                format!(
                    "{} 个入选目标都没有已接入的校验器或暂存产物可生成 SBOM（逐目标原因见上方告警）",
                    job.targets.len()
                )
            } else {
                format!(
                    "{} 个入选目标都没有已接入的校验器可跑（逐目标原因见上方告警）",
                    job.targets.len()
                )
            };
            return Err(Diagnostic::error(codes::E_VERIFY_0002, message).with_hint(
                "校验器按 TargetSpec.verify 声明注册：ios 的 codesign-verify / spctl、harmonyos 的 \
                 hap-sign-verify / hap-structure-check、quickapp 的 hap-toolkit-lint、web 系 TV 的 \
                 wgt-lint / ares-package / sandbox-selfcheck / sideload-structure-check、\
                 OpenBSD 的 portcheck、FreeBSD 的 pkg-check 已接入；\
                 其余 id 的归属见告警，可先用 polypack verify --reproducible 做可复现比对",
            ));
        }
        return Ok(0);
    }
    let code = reproducible(project, &job, host, json, events.as_mut())?;
    if args.sbom {
        generate_sboms(project, &job, host, events.as_mut())?;
    }
    Ok(code)
}

/// `--reproducible` 通路：同输入二跑比对（T-M2-06 验收口径）。
pub(crate) fn reproducible(
    project: &Project,
    job: &polypack_core::JobSpec,
    host: Host,
    json: bool,
    events: &mut dyn EventSink,
) -> Result<i32, Diagnostic> {
    if std::env::var_os("SOURCE_DATE_EPOCH").is_none() {
        warning(
            events,
            "SOURCE_DATE_EPOCH 未设置：含时间戳的产物在二跑间可能不一致，比对结果会如实报出差异（设 `export SOURCE_DATE_EPOCH=<秒>` 后重跑）",
        );
    }

    let mut compared = 0usize;
    for spec in &job.targets {
        if !spec.hosts.contains(&host) {
            warning(
                events,
                &format!(
                    "目标 {} 未做复现比对：非本机宿主（交叉打包的复现比对归 M2 之后）",
                    spec.id
                ),
            );
            continue;
        }
        if compare(project, spec, host, json, events)? {
            compared += 1;
        }
    }
    if compared == 0 {
        return Err(Diagnostic::error(
            codes::E_VERIFY_0002,
            format!(
                "{} 个入选目标都没有可复现比对的产物（逐目标跳过原因见上方告警）",
                job.targets.len()
            ),
        )
        .with_hint(
            "先跑 polypack build（本机宿主目标）把打包输入就绪，或补上缺失的打包工具；\
             也可用 --target 只比已就绪的目标",
        ));
    }
    Ok(0)
}
