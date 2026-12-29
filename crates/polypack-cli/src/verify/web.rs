//! PWA 结构审计（`pwa-audit`）。
use super::*;

/// PWA 三腿审计（`pwa-audit`，T-M5-10）：manifest / 离线能力 / 安装性的结构断言。
///
/// 与打包器同一份 manifest 校验（[`polypack_bundle::audit_pwa`] → `validate_manifest`），
/// 产物缺陷硬失败（E_VERIFY_0003），不降级成跳过。真浏览器腿（Chrome
/// `Page.getInstallabilityErrors` + 断网重载）不在 verify 进程内跑：它需要浏览器与静态
/// 托管，由 `ui/smoke/pwa/audit.mjs` 在 Chrome 在场时执行；Chrome 缺席时该脚本
/// SKIP-with-print，verify 的结构断言仍是本机的真跑面。
pub(crate) fn verify_pwa_audit(
    project: &Project,
    spec: &TargetSpec,
    ids: &[String],
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let site = project::app_packages_root(project)
        .join(&spec.id)
        .join("site");
    if !site.is_dir() {
        warning(
            events,
            &format!(
                "目标 {} 未校验：{} 不存在（先跑 polypack build 把静态站点流到打包暂存目录）",
                spec.id,
                site.display()
            ),
        );
        return Ok(false);
    }
    let audit = match polypack_bundle::audit_pwa(&site) {
        Ok(audit) => audit,
        Err(err) => {
            return Err(webtv_defect(
                spec,
                err.to_string(),
                "补齐 manifest / service worker / ≥144px 图标后重跑 polypack build --target chromeos-pwa",
            )
            .into());
        }
    };
    warning(
        events,
        &format!("目标 {} 的 PWA manifest 审计：{}", spec.id, audit.manifest),
    );
    warning(
        events,
        &format!("目标 {} 的 PWA 离线能力审计：{}", spec.id, audit.offline),
    );
    warning(
        events,
        &format!(
            "目标 {} 的 PWA 安装性审计：{}",
            spec.id, audit.installability
        ),
    );
    warning(
        events,
        &format!(
            "目标 {} 的真浏览器腿未在 verify 内跑：`node ui/smoke/pwa/audit.mjs --site {}` \
             （Chrome 缺席时 SKIP-with-print；manifest 结构断言已由本段真跑）",
            spec.id,
            site.display()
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

/// 暂存树内首个 `*.metainfo.xml`（限深，目录按名排序保证确定性）。
pub(crate) fn find_metainfo(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in &entries {
        if path.is_file()
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(".metainfo.xml"))
        {
            return Some(path.clone());
        }
    }
    for path in entries {
        if path.is_dir()
            && let Some(found) = find_metainfo(&path, depth - 1)
        {
            return Some(found);
        }
    }
    None
}
