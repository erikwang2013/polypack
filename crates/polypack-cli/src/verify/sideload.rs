//! 侧载与小游戏结构自检腿：Roku / KaiOS / TikTok Minis / Facebook Instant Games。
use super::*;

/// Roku 侧载结构自检腿（`sideload-structure-check`，T-M4-15）：与打包器**同一份**检查
/// （[`polypack_bundle::check_roku_structure`]：zip 根布局 + manifest 必填字段 + SceneGraph XML
/// 良构 + 焦点表 + BRS 形态；缺陷 E_BND_0006 硬失败）。真机侧载腿（ECP 探测 / `plugin_install`）
/// 本机不可得——T-M4-12 决策写明真机侧载为后续前置，告警里如实打印 SKIP 句，不假装跑过。
pub(crate) fn verify_roku_sideload(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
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
                "目标 {} 的产物有 {count} 份 zip（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_roku_structure(&package) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的侧载结构自检：{} 条目，manifest title={} 版本 {}.{}.{}，焦点表 {} 节点\
             （initial={}）",
            spec.id,
            structure.entries.len(),
            structure.title,
            structure.major,
            structure.minor,
            structure.build,
            structure.focus_nodes,
            structure.initial_focus
        ),
    );
    warning(
        events,
        &format!(
            "目标 {} 的真机侧载腿 SKIP-with-print：本机无 Roku SDK / 设备 / 模拟器（T-M4-12 \
             决策写明真机侧载为后续前置）；结构自检是本机真跑面",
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

/// KaiOS 包结构自检腿（`kaios-structure-check`）：与打包器**同一份**检查
/// （[`polypack_bundle::check_kaios_structure`]：zip 条目安全、`manifest.webapp` 必填字段
/// name / version / launch_path、入口存在；缺陷 E_BND_0006 硬失败）。本机无 KaiOS 设备 /
/// 模拟器与 KaiStore 凭据——设备 / 商店腿 SKIP-with-print，结构自检是本机真跑面。
pub(crate) fn verify_kaios_structure(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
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
                "目标 {} 的产物有 {count} 份 zip（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_kaios_structure(&package) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的包结构自检：{} 条目，manifest name={} 版本 {}，launch_path={}",
            spec.id,
            structure.entries.len(),
            structure.name,
            structure.version,
            structure.launch_path
        ),
    );
    warning(
        events,
        &format!(
            "目标 {} 的设备 / 商店腿 SKIP-with-print：本机无 KaiOS 设备 / 模拟器与 KaiStore \
             凭据（平台侧签名与提审在 KaiStore 完成）；结构自检是本机真跑面",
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

/// TikTok Minis zip 结构自检腿（`tiktok-minis-structure-check`）：与打包器**同一份**检查
/// （[`polypack_bundle::check_tiktok_minis_structure`]：`minis.config.json` build 字段 /
/// `minis.manifest.json` 资源树；缺陷 E_BND_0006 硬失败）。本机无
/// TikTok 开发者平台沙箱 / 上传入口——平台侧审核 SKIP-with-print，结构自检是真跑面。
pub(crate) fn verify_tiktok_minis_structure(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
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
                "目标 {} 的产物有 {count} 份 zip（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_tiktok_minis_structure(&package) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的包结构自检：{} 条目，minis.config.json htmlEntry={} outputDir={}，\
             resource_list {} 项",
            spec.id,
            structure.entries.len(),
            structure.html_entry,
            structure.output_dir,
            structure.resources
        ),
    );
    warning(
        events,
        &format!(
            "目标 {} 的平台侧沙箱 / 审核腿 SKIP-with-print：本机无 TikTok 开发者平台沙箱 / \
             上传入口（experimental，不声明商店受理）；结构自检是本机真跑面",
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

/// Facebook Instant Games zip 结构自检腿（`facebook-instant-games-structure-check`）：
/// 与打包器**同一份**检查（[`polypack_bundle::check_facebook_instant_games_structure`]：
/// `fbapp-config.json` 字段；缺陷 E_BND_0006 硬失败）。本机无 Meta
/// 应用后台 / 沙箱——平台侧审核 SKIP-with-print，结构自检是真跑面。
pub(crate) fn verify_facebook_instant_games_structure(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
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
                "目标 {} 的产物有 {count} 份 zip（取最新一份 {}）",
                spec.id,
                package.display()
            ),
        );
    }
    let structure = match polypack_bundle::check_facebook_instant_games_structure(&package) {
        Ok(structure) => structure,
        Err(err) => return Err(bundle_diagnostic(spec, &err).into()),
    };
    warning(
        events,
        &format!(
            "目标 {} 的包结构自检：{} 条目，fbapp-config.json platform_version={} \
             orientation={} navigation_menu_version={}",
            spec.id,
            structure.entries.len(),
            structure.platform_version,
            structure.orientation,
            structure.navigation_menu_version
        ),
    );
    warning(
        events,
        &format!(
            "目标 {} 的平台侧沙箱 / 审核腿 SKIP-with-print：本机无 Meta 应用后台 / 沙箱\
             （experimental，不声明商店受理）；结构自检是本机真跑面",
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
