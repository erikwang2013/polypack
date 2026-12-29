//! BSD 家族校验腿：OpenBSD ports / FreeBSD pkg / pkgsrc。
use super::*;

/// OpenBSD ports 校验腿（`portcheck`，T-M5-07）：先跑与打包器**同一份**结构检查
/// （[`polypack_bundle::check_ports_structure`]：Makefile 必填项 / DESCR / PLIST 与载荷双向一致，
/// 缺陷硬失败），官方 `portcheck -N` 在场时对端口目录再真跑一遍（非零退出 = 端口缺陷硬失败）；
/// Linux 宿主通常无 portcheck（OpenBSD base 工具），缺席按环境槽告警跳过并注记——内建结构
/// 断言是本机的真跑面，VM 真跑归 T-M5-09。
pub(crate) fn verify_ports(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((port, count)) = staged_ports_dir(&staged) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 ports/<DISTNAME>/（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 个 ports 目录（取 {}）",
                spec.id,
                port.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_ports_structure(&port) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 ports 结构检查：{} 个 PLIST 条目，DISTNAME={}，MAINTAINER={}",
            spec.id,
            structure.entries.len(),
            structure.distname,
            structure.maintainer
        ),
    );
    if polypack_bundle::exec::tool_present("portcheck") {
        let command = polypack_bundle::Command::new("portcheck", ["-N".to_string()]).in_dir(&port);
        match polypack_bundle::exec::run(&command) {
            Ok(_) => warning(
                events,
                &format!("目标 {} 的 portcheck 真跑通过：{}", spec.id, command.line()),
            ),
            Err(err @ BundleError::ToolMissing { .. }) => {
                warning(
                    events,
                    &format!("目标 {} 的 portcheck 未跑：{err}", spec.id),
                );
            }
            Err(err) => {
                return Err(webtv_defect(
                    spec,
                    format!("portcheck 判决不通过：{err}"),
                    "修 Makefile / pkg/PLIST / pkg/DESCR 后重跑 polypack build --target openbsd",
                )
                .into());
            }
        }
    } else {
        warning(
            events,
            &format!(
                "目标 {} 的 portcheck 未跑：PATH 无 portcheck（内建结构断言已过；OpenBSD VM \
                 真跑归 T-M5-09）",
                spec.id
            ),
        );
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

/// FreeBSD pkg 校验腿（`pkg-check`，T-M5-06）：先跑与打包器**同一份**结构检查
/// （[`polypack_bundle::check_pkg_structure`]：+MANIFEST 必填项 / prefix 安全 / 暂存树与
/// manifest 同源，缺陷硬失败）；`pkg` 在场时对 `.pkg` 产物跑 `pkg info -F`，已安装时再跑
/// `pkg check -s`（非零退出 = 包缺陷硬失败）。Linux 宿主通常无 pkg(8)，缺席按环境槽告警
/// 跳过并注记——内建结构断言是本机真跑面，`pkg create` / 安装冒烟归 T-M5-09 FreeBSD VM。
pub(crate) fn verify_pkg(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((stage, manifest, count)) = staged_pkg(&staged) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.pkgstage（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份 pkgstage（取 {}）",
                spec.id,
                stage.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_pkg_structure(&stage, &manifest) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 pkg 结构检查：{} 个文件，name={}-{}，origin={}，prefix={}",
            spec.id,
            structure.files.len(),
            structure.name,
            structure.version,
            structure.origin,
            structure.prefix
        ),
    );
    let pkg = stage.with_extension("pkg");
    if polypack_bundle::exec::tool_present("pkg") {
        if pkg.is_file() {
            let command = polypack_bundle::Command::new(
                "pkg",
                [
                    "info".to_string(),
                    "-F".to_string(),
                    pkg.display().to_string(),
                ],
            );
            match polypack_bundle::exec::run(&command) {
                Ok(_) => warning(
                    events,
                    &format!(
                        "目标 {} 的 pkg info -F 真跑通过：{}",
                        spec.id,
                        command.line()
                    ),
                ),
                Err(err @ BundleError::ToolMissing { .. }) => {
                    warning(
                        events,
                        &format!("目标 {} 的 pkg info -F 未跑：{err}", spec.id),
                    );
                }
                Err(err) => {
                    return Err(webtv_defect(
                        spec,
                        format!("pkg info -F 判决不通过：{err}"),
                        "在 FreeBSD VM 上重跑 polypack build --target freebsd 生成 .pkg 后重试 polypack verify",
                    )
                    .into());
                }
            }
        } else {
            warning(
                events,
                &format!(
                    "目标 {} 的 pkg info -F 未跑：{} 下没有 .pkg（Linux 交叉发起只生成暂存树；\
                     pkg create 与安装冒烟归 FreeBSD VM（T-M5-09））",
                    spec.id,
                    staged.display()
                ),
            );
        }
        let installed = polypack_bundle::Command::new(
            "pkg",
            [
                "info".to_string(),
                "-e".to_string(),
                format!("{}-{}", structure.name, structure.version),
            ],
        );
        if polypack_bundle::exec::run(&installed).is_ok() {
            let command = polypack_bundle::Command::new(
                "pkg",
                [
                    "check".to_string(),
                    "-s".to_string(),
                    structure.name.clone(),
                ],
            );
            match polypack_bundle::exec::run(&command) {
                Ok(_) => warning(
                    events,
                    &format!(
                        "目标 {} 的 pkg check -s 真跑通过：{}",
                        spec.id,
                        command.line()
                    ),
                ),
                Err(err @ BundleError::ToolMissing { .. }) => {
                    warning(
                        events,
                        &format!("目标 {} 的 pkg check -s 未跑：{err}", spec.id),
                    );
                }
                Err(err) => {
                    return Err(webtv_defect(
                        spec,
                        format!("pkg check -s 判决不通过：{err}"),
                        "重新 pkg install 后重试；持续失败按 pkg check 输出修包内容",
                    )
                    .into());
                }
            }
        } else {
            warning(
                events,
                &format!(
                    "目标 {} 的 pkg check -s 未跑：本机未安装 {}-{}（安装冒烟 pkg install -y \
                     归 FreeBSD VM（T-M5-09））",
                    spec.id, structure.name, structure.version
                ),
            );
        }
    } else {
        warning(
            events,
            &format!(
                "目标 {} 的 pkg check 未跑：PATH 无 pkg（内建结构断言已过；pkg create / \
                 pkg check / 安装冒烟归 FreeBSD VM（T-M5-09））",
                spec.id
            ),
        );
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

/// NetBSD / DragonFly pkgsrc 校验腿（`pkgsrc-check`，T-M5-08）：先跑与打包器**同一份**结构
/// 检查（[`polypack_bundle::check_pkgsrc_structure`]：Makefile 必填项 / DESCR / PLIST 与载荷
/// 双向一致，缺陷硬失败）；骨架位于 pkgsrc 树内且 `bmake` 在场时对包目录跑 `bmake package`
/// （非零退出 = 包缺陷硬失败）。Linux 交叉发起只有树外骨架，`bmake` 缺席或基础设施不在时
/// 按环境槽告警跳过并注记——内建结构断言是本机真跑面，VM 真跑归 NetBSD（T-M5-09）。
pub(crate) fn verify_pkgsrc(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((port, count)) = staged_pkgsrc_dir(&staged) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 pkgsrc/<DISTNAME>/（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 个 pkgsrc 骨架（取 {}）",
                spec.id,
                port.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_pkgsrc_structure(&port) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 pkgsrc 结构检查：{} 个 PLIST 条目，DISTNAME={}（name={} version={}）",
            spec.id,
            structure.entries.len(),
            structure.distname,
            structure.name,
            structure.version
        ),
    );
    let tree_mk = port.join("../../mk/bsd.pkg.mk");
    if polypack_bundle::exec::tool_present("bmake") && tree_mk.is_file() {
        let command = polypack_bundle::Command::new("bmake", ["package".to_string()]).in_dir(&port);
        match polypack_bundle::exec::run(&command) {
            Ok(_) => warning(
                events,
                &format!(
                    "目标 {} 的 bmake package 真跑通过：{}",
                    spec.id,
                    command.line()
                ),
            ),
            Err(err @ BundleError::ToolMissing { .. }) => {
                warning(
                    events,
                    &format!("目标 {} 的 bmake package 未跑：{err}", spec.id),
                );
            }
            Err(err) => {
                return Err(webtv_defect(
                    spec,
                    format!("bmake package 判决不通过：{err}"),
                    "按 bmake 输出修 Makefile / PLIST / DESCR 后重跑；骨架须位于 pkgsrc 树 \
                     misc/<DISTNAME>（NetBSD VM，T-M5-09）",
                )
                .into());
            }
        }
    } else if polypack_bundle::exec::tool_present("bmake") {
        warning(
            events,
            &format!(
                "目标 {} 的 bmake package 未跑：骨架在 pkgsrc 树外（缺 {}；内建结构断言已过，\
                 bmake 真跑归 NetBSD VM（T-M5-09））",
                spec.id,
                tree_mk.display()
            ),
        );
    } else {
        warning(
            events,
            &format!(
                "目标 {} 的 bmake package 未跑：PATH 无 bmake（内建结构断言已过；bmake package / \
                 pkg_add 真跑归 NetBSD VM（T-M5-09））",
                spec.id
            ),
        );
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
