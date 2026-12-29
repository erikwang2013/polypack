//! 电视 / 大屏 Web 系校验腿：Tizen `.wgt` / webOS `.ipk` / 沙箱自检。
use super::*;

/// web 系 TV 腿的产物缺陷诊断（产物缺陷硬失败，绝不降级成跳过；`hint` 给可执行的下一步）。
pub(crate) fn webtv_defect(
    spec: &TargetSpec,
    message: impl Into<String>,
    hint: &str,
) -> Diagnostic {
    Diagnostic::error(
        codes::E_VERIFY_0003,
        format!("目标 {} 的产物校验失败：{}", spec.id, message.into()),
    )
    .with_hint(hint.to_string())
}

/// Tizen `.wgt` 校验腿（`wgt-lint`，T-M4-08）：先跑与打包器**同一份**结构检查
/// （[`polypack_bundle::check_wgt_structure`]：清单必填项 + 引用存在性，缺陷硬失败），官方
/// `wgt-lint` 在场时对产物再真跑一遍（非零退出 = 产物缺陷硬失败）；SDK 校验器缺席按环境槽
/// 告警跳过并注记（口径同 M3 devtools 腿：不假装校验过，内建结构断言是本机的真跑面）。
pub(crate) fn verify_wgt_lint(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((wgt, count)) = staged_file(&staged, "wgt") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.wgt（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份 .wgt（取最新一份 {}）",
                spec.id,
                wgt.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_wgt_structure(&wgt) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 .wgt 结构检查：{} 条目，tizen:application@id={}（profile {}，入口 {}）",
            spec.id,
            structure.entries.len(),
            structure.app_id,
            structure.profile,
            structure.content_src
        ),
    );
    match polypack_bundle::wgt_lint_tool() {
        Ok(tool) => {
            let command = polypack_bundle::Command::new(
                tool.display().to_string(),
                [wgt.display().to_string()],
            );
            match polypack_bundle::exec::run(&command) {
                Ok(_) => warning(
                    events,
                    &format!("目标 {} 的 wgt-lint 真跑通过：{}", spec.id, command.line()),
                ),
                Err(err @ BundleError::ToolMissing { .. }) => {
                    warning(events, &format!("目标 {} 的 wgt-lint 未跑：{err}", spec.id));
                }
                Err(err) => {
                    return Err(webtv_defect(
                        spec,
                        format!("wgt-lint 判决不通过：{err}"),
                        "修 manifest / 载荷后重跑 polypack build --target tizen-tv",
                    )
                    .into());
                }
            }
        }
        Err(reason) => warning(
            events,
            &format!(
                "目标 {} 的 wgt-lint 未跑：{reason}（内建结构断言已过；SDK 校验器缺席如实注记）",
                spec.id
            ),
        ),
    }
    for id in ids {
        events.emit(&BuildEvent::Verified {
            checker: id.clone(),
            ok: true,
            target: Some(spec.id.clone()),
        });
    }
    Ok(true)
}

/// webOS `.ipk` 校验腿（`ares-package`，T-M4-09）：先跑与打包器**同一份**结构检查
/// （[`polypack_bundle::check_ipk_structure`]：ar 成员序 + control 字段 + appinfo 交叉 + 载荷条目，
/// 缺陷硬失败），官方 `ares-package` 在场时对暂存载荷目录再真跑一遍（输出进独立 scratch，
/// 不动本打包器的确定性 `.ipk`；非零退出 = 载荷缺陷硬失败）；缺席按环境槽告警跳过并注记。
pub(crate) fn verify_ares_package(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((ipk, count)) = staged_file(&staged, "ipk") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.ipk（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份 .ipk（取最新一份 {}）",
                spec.id,
                ipk.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_ipk_structure(&ipk) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 .ipk 结构检查：{} 条目，control Package={} Version={}（appinfo id={} type={}）",
            spec.id,
            structure.entries.len(),
            structure.package,
            structure.version,
            structure.app_id,
            structure.app_type
        ),
    );
    let app = staged.join("ipk").join("app");
    match polypack_bundle::ares_package_tool() {
        Ok(tool) if app.is_dir() => {
            // ares-package 是打包器兼校验器（吃载荷目录）：对暂存载荷真跑，输出进独立 scratch
            let scratch = staged.join("ipk").join("verify-ares");
            let command = polypack_bundle::Command::new(
                tool.display().to_string(),
                [
                    app.display().to_string(),
                    "-o".to_string(),
                    scratch.display().to_string(),
                ],
            )
            .in_dir(staged.join("ipk"));
            match polypack_bundle::exec::run(&command) {
                Ok(_) => warning(
                    events,
                    &format!(
                        "目标 {} 的 ares-package 真跑通过：{}",
                        spec.id,
                        command.line()
                    ),
                ),
                Err(err @ BundleError::ToolMissing { .. }) => {
                    warning(
                        events,
                        &format!("目标 {} 的 ares-package 未跑：{err}", spec.id),
                    );
                }
                Err(err) => {
                    return Err(webtv_defect(
                        spec,
                        format!("ares-package 判决不通过：{err}"),
                        "修 appinfo / 载荷后重跑 polypack build --target webos-tv",
                    )
                    .into());
                }
            }
        }
        Ok(_) => warning(
            events,
            &format!(
                "目标 {} 的 ares-package 未跑：暂存载荷目录 {} 不在场（内建结构断言已过；可重跑 \
                 polypack build --target webos-tv 重建暂存面）",
                spec.id,
                app.display()
            ),
        ),
        Err(reason) => warning(
            events,
            &format!(
                "目标 {} 的 ares-package 未跑：{reason}（内建结构断言已过；SDK 校验器缺席如实注记）",
                spec.id
            ),
        ),
    }
    for id in ids {
        events.emit(&BuildEvent::Verified {
            checker: id.clone(),
            ok: true,
            target: Some(spec.id.clone()),
        });
    }
    Ok(true)
}

/// VIDAA / Vizio 应用包沙箱自检腿（`sandbox-selfcheck`，T-M4-10）：与打包器**同一份**检查
/// （[`polypack_bundle::check_web_app_structure`] 三条规则：入口文件 / 清单字段 / 体积；缺陷硬失败），
/// 体积上限按 `[budget].size` 判定——与 `package` 阶段同一门禁（`fail` 策略下硬失败，
/// 判定结果照进事件流）。两平台无本地 SDK 校验器（目标声明只挂本 id），自检即真跑面。
pub(crate) fn verify_sandbox_selfcheck(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let Some(platform) = polypack_bundle::WebAppPlatform::from_target(&spec.id) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：sandbox-selfcheck 只服务 vidaa-tv / smartcast-tv 两个 web TV 目标",
                spec.id
            ),
        );
        return Ok(false);
    };
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((package, count)) = staged_file(&staged, "zip") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.zip（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份包（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_web_app_structure(&package, platform) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    // 体积规则：与 package 阶段同一判据（[budget].size / policy；`startup_ms` 尚无采集来源）
    let budget = polypack_core::job::Budget {
        size: project.config.budget.size,
        startup_ms: None,
        policy: project.config.budget.policy,
    };
    let mut volume = format!(
        "体积 {} 字节（未设 [budget].size，不设门禁）",
        structure.bytes
    );
    if let Some(verdict) = polypack_core::budget::size_verdict(structure.bytes, &budget) {
        events.emit(&verdict.event(&spec.id, &spec.package.format));
        if verdict.exceeded && budget.policy == polypack_core::job::SizePolicy::Fail {
            return Err(verdict.failure(&spec.id, &spec.package.format).into());
        }
        volume = format!(
            "体积 {} 字节（预算上限 {}，{}）",
            structure.bytes,
            verdict.limit,
            if verdict.exceeded {
                "超预算（策略 warn）"
            } else {
                "在预算内"
            }
        );
    }
    warning(
        events,
        &format!(
            "目标 {} 的沙箱自检：{} 条目，入口 {}（清单 {} 字段齐备），{}",
            spec.id,
            structure.entries.len(),
            structure.entry,
            structure.manifest,
            volume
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
