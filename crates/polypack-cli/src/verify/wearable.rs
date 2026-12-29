//! 穿戴校验腿：Fitbit `.fba` / Zepp `.zab` / Garmin `.iq`。
use super::*;

/// Fitbit `.fba` 校验腿（`fitbit-structure-check`，T-M7-07）：与打包器**同一份**检查
/// （[`polypack_bundle::check_fitbit_structure`]：外层应用清单、每家族 `device-<family>.zip`、
/// 组件清单三层；缺陷 E_BND_0006 硬失败）。官方 `fitbit-build` 只作工具在场自检
/// （`--help`）：本机缺席 SKIP-with-print，结构断言是真跑面；产物组装不依赖 CLI。
pub(crate) fn verify_fitbit(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((package, count)) = staged_file(&staged, "fba") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.fba（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份 .fba（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_fitbit_structure(&package) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 .fba 结构自检：{} 条目，appId={} buildId={}，设备家族 {}（入口 {}）{}",
            spec.id,
            structure.entries.len(),
            structure.app_id,
            structure.build_id,
            structure.families.join(", "),
            structure.device_main,
            if structure.companion {
                "，含 companion.zip"
            } else {
                ""
            }
        ),
    );
    match polypack_bundle::exec::tool_path("fitbit-build") {
        Some(tool) => {
            let command = polypack_bundle::Command::new(tool.display().to_string(), ["--help"]);
            match polypack_bundle::exec::run(&command) {
                Ok(_) => warning(
                    events,
                    &format!(
                        "目标 {} 的 fitbit-build 自检真跑通过：{}",
                        spec.id,
                        command.line()
                    ),
                ),
                Err(err) => warning(
                    events,
                    &format!(
                        "目标 {} 的 fitbit-build 自检未通过：{err}（内建结构断言已过；官方 CLI 承载的是 \
                         TS / rollup 编译与打包腿，不在本项目产物链）",
                        spec.id
                    ),
                ),
            }
        }
        None => warning(
            events,
            &format!(
                "目标 {} 的 fitbit-build 自检 SKIP-with-print：PATH 里没有 fitbit-build（Fitbit OS \
                 SDK 未安装）；内建结构断言已真跑，产物组装不依赖官方 CLI",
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

/// Zepp `.zab` 校验腿（`zepp-structure-check`，T-M7-08）：与打包器**同一份**检查
/// （[`polypack_bundle::check_zepp_structure`]：外层清单 + zpk 的 md5 同源 + `device.zip`
/// 内 `app.json` 交叉；缺陷硬失败）。官方 `zeus` 只作工具在场自检（`--version`），
/// 模拟器安装腿本机不可得——两者缺席均 SKIP-with-print，结构断言是真跑面。
pub(crate) fn verify_zepp(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((package, count)) = staged_file(&staged, "zab") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.zab（先跑 polypack build 把产物流到打包暂存目录）",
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
                "目标 {} 的产物有 {count} 份 .zab（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_zepp_structure(&package) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 .zab 结构自检：{} 条目，configVersion={}，appName={} appId={} 版本 {}({})，\
             zpk={}（md5 同源），device.zip {} 条目{}",
            spec.id,
            structure.entries.len(),
            structure.config_version,
            structure.app_name,
            structure.app_id,
            structure.version_name,
            structure.version_code,
            structure.zpk_name,
            structure.device_entries.len(),
            if structure.has_app_side {
                "，含 app-side.zip"
            } else {
                ""
            }
        ),
    );
    match polypack_bundle::exec::tool_path("zeus") {
        Some(tool) => {
            let command = polypack_bundle::Command::new(tool.display().to_string(), ["--version"]);
            match polypack_bundle::exec::run(&command) {
                Ok(_) => warning(
                    events,
                    &format!("目标 {} 的 zeus 自检真跑通过：{}", spec.id, command.line()),
                ),
                Err(err) => warning(
                    events,
                    &format!(
                        "目标 {} 的 zeus 自检未通过：{err}（内建结构断言已过；官方 CLI 承载的是 \
                         qjsc 编译与 App Store 打包腿，不在本项目产物链）",
                        spec.id
                    ),
                ),
            }
        }
        None => warning(
            events,
            &format!(
                "目标 {} 的 zeus 自检 SKIP-with-print：PATH 里没有 zeus（Zepp 开发者工具未安装）",
                spec.id
            ),
        ),
    }
    warning(
        events,
        &format!(
            "目标 {} 的模拟器安装腿 SKIP-with-print：本机无 Zepp 模拟器 / 开发者工具；\
             内建结构断言与官方 zpm 打包形态是本机真跑面，安装性待有模拟器的环境复核",
            spec.id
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

/// Garmin Connect IQ `.iq` 校验腿（`iq-structure-check`，T-M7-09）：与打包器**同一份**
/// 结构检查（[`polypack_bundle::check_garmin_iq_structure`]：包根 `manifest.xml` + ≥1 个
/// 按设备 `.prg`）。编译器 / SDK / 开发者密钥是打包环境槽；verify 只校验已产出的 `.iq`，
/// 缺产物时如实告警跳过，绝不假装编译或设备验证过。
pub(crate) fn verify_garmin(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let staged = project::app_packages_root(project).join(&spec.id);
    let Some((package, count)) = staged_file(&staged, "iq") else {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 下没有 *.iq（先跑 polypack build 把产物流到打包暂存目录；\
                 Connect IQ SDK / $CIQ_DEVKEY 缺席时打包按环境槽跳过）",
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
                "目标 {} 的产物有 {count} 份 .iq（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_garmin_iq_structure(&package) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的 .iq 结构自检：{} 条目，按设备 .prg {} 个（{}），{} 字节",
            spec.id,
            structure.entries.len(),
            structure.prg_entries.len(),
            structure.prg_entries.join(", "),
            structure.bytes
        ),
    );
    warning(
        events,
        &format!(
            "目标 {} 的 Connect IQ 编译 / 真机腿 SKIP-with-print：本机不执行 monkeyc 与设备走查；\
             结构自检已真跑，编译器实证需 Connect IQ SDK + 开发者密钥",
            spec.id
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
