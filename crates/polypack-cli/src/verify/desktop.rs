//! 桌面 / Linux 包校验腿：deb / rpm / AppImage / Flatpak / Snap。
use super::*;

/// deb 腿（`lintian`）：与打包器同一份结构检查 + 在场时官方 lintian 的真跑判决。
pub(crate) fn verify_deb_lint(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((deb, count)) = staged_file(&staged, "deb") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.deb（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份 .deb（取最新一份 {}）",
                spec.id,
                deb.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_deb_structure(&deb) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 .deb 结构检查：{}-{} {}，Depends={}，{} 个数据段条目",
            spec.id,
            structure.package,
            structure.version,
            structure.architecture,
            if structure.depends.is_empty() {
                "(无)"
            } else {
                &structure.depends
            },
            structure.entries.len()
        ),
    );
    if polypack_bundle::exec::tool_present("lintian") {
        let command = polypack_bundle::Command::new(
            "lintian",
            [
                "--fail-on".to_string(),
                "error".to_string(),
                deb.display().to_string(),
            ],
        );
        match polypack_bundle::exec::run(&command) {
            Ok(output) => {
                let errors = lint_error_lines(&output.stdout, &output.stderr);
                if !errors.is_empty() {
                    return Err(webtv_defect(
                        spec,
                        format!("lintian 判出 error：{}", errors.join("；")),
                        "修 control / 维护者脚本 / 数据段后重跑 polypack build --target ubuntu",
                    )
                    .into());
                }
                warning(
                    events,
                    &format!("目标 {} 的 lintian 真跑通过（--fail-on error）", spec.id),
                );
            }
            Err(err @ BundleError::ToolMissing { .. }) => {
                warning(events, &format!("目标 {} 的 lintian 未跑：{err}", spec.id));
            }
            Err(err) => {
                return Err(webtv_defect(
                    spec,
                    format!("lintian 判决不通过：{err}"),
                    "修产物后重跑 polypack build --target ubuntu",
                )
                .into());
            }
        }
    } else {
        warning(
            events,
            &format!(
                "目标 {} 的 lintian 未跑：本机无 lintian（内建结构断言已过）",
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

/// rpm 腿（`rpmlint`）：纯 Rust 头部结构检查 + 在场时官方 rpmlint 的真跑判决。
pub(crate) fn verify_rpm_lint(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((rpm, count)) = staged_file(&staged, "rpm") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.rpm（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份 .rpm（取最新一份 {}）",
                spec.id,
                rpm.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_rpm_structure(&rpm) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 .rpm 头部检查：{}-{}-{}.{}，License={}，{} 个文件",
            spec.id,
            structure.name,
            structure.version,
            structure.release,
            structure.arch,
            structure.license,
            structure.files.len()
        ),
    );
    if polypack_bundle::exec::tool_present("rpmlint") {
        let command = polypack_bundle::Command::new("rpmlint", [rpm.display().to_string()]);
        match polypack_bundle::exec::run(&command) {
            Ok(output) => {
                let errors = lint_error_lines(&output.stdout, &output.stderr);
                if !errors.is_empty() {
                    return Err(webtv_defect(
                        spec,
                        format!("rpmlint 判出 error：{}", errors.join("；")),
                        "修 spec / 载荷后重跑 polypack build --target fedora",
                    )
                    .into());
                }
                warning(events, &format!("目标 {} 的 rpmlint 真跑通过", spec.id));
            }
            Err(err @ BundleError::ToolMissing { .. }) => {
                warning(events, &format!("目标 {} 的 rpmlint 未跑：{err}", spec.id));
            }
            Err(err) => {
                return Err(webtv_defect(
                    spec,
                    format!("rpmlint 判决不通过：{err}"),
                    "修产物后重跑 polypack build --target fedora",
                )
                .into());
            }
        }
    } else {
        warning(
            events,
            &format!(
                "目标 {} 的 rpmlint 未跑：本机无 rpmlint（内建头部断言已过）",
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

/// AppImage 腿（`appimage-structure`）：AppDir 结构（打包器同一实现）+ 单文件 ELF 头。
pub(crate) fn verify_appimage_structure(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let appdir = staged_dir(&staged, ".AppDir");
    let image = staged_file(&staged, "AppImage");
    if appdir.is_none() && image.is_none() {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.AppDir / *.AppImage（先跑 polypack build 把产物流到打包暂存目录）",
                spec.id,
                staged.display()
            ),
        );
        return Ok(false);
    }
    if let Some((dir, count)) = &appdir {
        if *count > 1 {
            warning(
                events,
                &format!(
                    "目标 {} 的产物有 {count} 份 AppDir（取最新一份 {}）",
                    spec.id,
                    dir.display()
                ),
            );
        }
        let structure = match polypack_bundle::check_appdir_structure(dir) {
            Ok(structure) => structure,
            Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
        };
        warning(
            events,
            &format!(
                "目标 {} 的 AppDir 结构检查：{} 条目，desktop={}，metainfo={}，图标 {} 枚",
                spec.id, structure.entries, structure.desktop, structure.metainfo, structure.icons
            ),
        );
    }
    if let Some((path, _)) = &image {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) => {
                return Err(webtv_defect(
                    spec,
                    format!("AppImage 读取失败（{}）：{err}", path.display()),
                    "重跑 polypack build --target linux",
                )
                .into());
            }
        };
        if !bytes.starts_with(b"\x7fELF") {
            return Err(webtv_defect(
                spec,
                format!("{} 不是 ELF AppImage", path.display()),
                "重跑 polypack build --target linux（appimagetool 产物应为 ELF）",
            )
            .into());
        }
        warning(
            events,
            &format!(
                "目标 {} 的 AppImage 文件头检查：ELF，{} 字节",
                spec.id,
                bytes.len()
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

/// Flatpak 腿（`flatpak-lint`）：manifest + 载荷 + 最小 finish-args 集。
pub(crate) fn verify_flatpak_lint(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((dir, _)) = staged_dir(&staged, "-flatpak.stage") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *-flatpak.stage（Flatpak 产物须先把 [targets.{}].format \
                 设为 flatpak 再跑 polypack build）",
                spec.id,
                staged.display(),
                spec.id
            ),
        );
        return Ok(false);
    };
    let structure = match polypack_bundle::check_flatpak_structure(&dir) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 Flatpak 结构检查：app-id={}，{}，command={}，权限 {:?}，{} 个载荷文件",
            spec.id,
            structure.app_id,
            structure.runtime,
            structure.command,
            structure.finish_args,
            structure.files.len()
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

/// Snap 腿（`snap-lint`）：snapcraft.yaml + 接口声明 + 载荷。
pub(crate) fn verify_snap_lint(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((dir, _)) = staged_dir(&staged, "-snap.stage") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *-snap.stage（Snap 产物须先把 [targets.{}].format 设为 \
                 snap 再跑 polypack build）",
                spec.id,
                staged.display(),
                spec.id
            ),
        );
        return Ok(false);
    };
    let structure = match polypack_bundle::check_snap_structure(&dir) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 Snap 结构检查：name={}，{}，confinement={}，plugs={:?}，{} 个载荷文件",
            spec.id,
            structure.name,
            structure.base,
            structure.confinement,
            structure.plugs,
            structure.files.len()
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

/// AppStream 腿（`appstream-validate`）：暂存树里的 `<id>.metainfo.xml` 结构检查 +
/// 在场时官方 `appstreamcli validate`（warning 不计，`E:` 行硬失败）。
pub(crate) fn verify_appstream_validate(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    // 暂存树形态：deb / rpm 原生文件（元数据需解包，见告警）；AppDir =
    // `<名>.AppDir/usr/share/metainfo/`、Flatpak = `<名>-flatpak.stage/files/share/metainfo/`、
    // Snap 同形 → 最多 5 层目录，留一层余量。
    let Some(metainfo) = find_metainfo(&staged, 6) else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.metainfo.xml（先跑 polypack build；deb / rpm 内嵌元数据 \
                 须解包后校验）",
                spec.id,
                staged.display()
            ),
        );
        return Ok(false);
    };
    let internal = match polypack_bundle::packagers::linux::check_appstream_metainfo(&metainfo) {
        Ok(meta) => meta,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    if polypack_bundle::exec::tool_present("appstreamcli") {
        let command = polypack_bundle::Command::new(
            "appstreamcli",
            [
                "validate".to_string(),
                "--no-net".to_string(),
                metainfo.display().to_string(),
            ],
        );
        match polypack_bundle::exec::run(&command) {
            Ok(output) => {
                let errors = lint_error_lines(&output.stdout, &output.stderr);
                if !errors.is_empty() {
                    return Err(webtv_defect(
                        spec,
                        format!("appstreamcli 判出 error：{}", errors.join("；")),
                        "修 AppStream 元数据（id / license / release date）后重跑 polypack build",
                    )
                    .into());
                }
                warning(
                    events,
                    &format!(
                        "目标 {} 的 appstreamcli validate 真跑通过（warning 不计）",
                        spec.id
                    ),
                );
            }
            // appstreamcli 1.0.5 对 warning 也以 3 退出（error 为 1）：只有 `E:` 行是硬失败。
            Err(BundleError::ToolFailed { status, stderr, .. })
                if status == "3" && lint_error_lines(b"", stderr.as_bytes()).is_empty() =>
            {
                warning(
                    events,
                    &format!(
                        "目标 {} 的 appstreamcli validate 通过（退出码 3 = warning/info，不计；{}）",
                        spec.id,
                        stderr.lines().next().unwrap_or("").trim()
                    ),
                );
            }
            Err(err @ BundleError::ToolMissing { .. }) => {
                warning(
                    events,
                    &format!("目标 {} 的 appstreamcli 未跑：{err}", spec.id),
                );
            }
            Err(err) => {
                return Err(webtv_defect(
                    spec,
                    format!("appstreamcli 判决不通过：{err}"),
                    "修 AppStream 元数据后重跑 polypack build",
                )
                .into());
            }
        }
    } else {
        warning(
            events,
            &format!(
                "目标 {} 的 appstreamcli 未跑：本机无 appstreamcli（内建结构断言已过）",
                spec.id
            ),
        );
    }
    warning(
        events,
        &format!(
            "目标 {} 的 AppStream 结构检查：id={}，name={}，summary={}",
            spec.id, internal.id, internal.name, internal.summary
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
