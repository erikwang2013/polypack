//! `verify` 阶段（DAG 节点）与逐目标校验分发。
use super::*;

/// `verify` 阶段：按 `TargetSpec.verify` 注册表逐目标跑已接入的校验器。
///
/// 宿主门控与 `package` 阶段同判据：只校验「本机宿主目标」，交叉目标的校验走远程农场
/// （T-M2-13）。全部目标都跳过时如实返回 `Skipped`（原因里点名），绝不假装校验过。
pub struct VerifyStage;

impl Stage for VerifyStage {
    fn name(&self) -> &'static str {
        "verify"
    }

    fn plan(&self, _job: &JobSpec) -> Result<(), StageError> {
        Ok(())
    }

    fn run(&self, ctx: &mut StageContext<'_>) -> Result<StageOutcome, StageError> {
        let Some(project) = ctx.project else {
            return Ok(StageOutcome::Skipped {
                reason: "缺少项目上下文".to_string(),
            });
        };
        let Some(host) = current_host() else {
            return Ok(StageOutcome::Skipped {
                reason: "无法识别宿主（交叉目标的校验归 M2 之后）".to_string(),
            });
        };
        let verified = verify_targets(project, &ctx.job.targets, host, ctx.events)?;
        if verified == 0 {
            return Ok(StageOutcome::Skipped {
                reason: format!(
                    "{} 个入选目标都没有已接入的校验器可跑（见 verify 告警）",
                    ctx.job.targets.len()
                ),
            });
        }
        Ok(StageOutcome::Done)
    }
}

/// 逐目标跑已接入的校验器；返回真的跑过的目标数（跳过已在事件流里说明原因）。
///
/// `polypack verify`（声明校验器通路）与 [`VerifyStage`] 共用本函数，保证「显式校验」与
/// 「构建内校验」口径一致。
pub(crate) fn verify_targets(
    project: &Project,
    specs: &[TargetSpec],
    host: Host,
    events: &mut dyn EventSink,
) -> Result<usize, StageError> {
    let mut verified = 0usize;
    for spec in specs {
        if !spec.hosts.contains(&host) {
            warning(
                events,
                &format!(
                    "目标 {} 未校验：非本机宿主（交叉目标的校验归 M2 之后）",
                    spec.id
                ),
            );
            events.emit(&BuildEvent::Skipped {
                stage: "verify".to_string(),
                target: spec.id.clone(),
                reason: "非本机宿主（交叉目标的校验归 M2 之后）".to_string(),
            });
            continue;
        }
        if verify_target(project, spec, events)? {
            verified += 1;
        }
    }
    Ok(verified)
}

/// 校验单个目标；返回是否真的校验了（`false` = 告警跳过并已说明原因）。
pub(crate) fn verify_target(
    project: &Project,
    spec: &TargetSpec,
    events: &mut dyn EventSink,
) -> Result<bool, StageError> {
    let mut unserved: Vec<String> = Vec::new();
    let mut ios_ids: Vec<String> = Vec::new();
    let mut hap_sign_ids: Vec<String> = Vec::new();
    let mut hap_structure_ids: Vec<String> = Vec::new();
    let mut quickapp_lint_ids: Vec<String> = Vec::new();
    let mut wgt_lint_ids: Vec<String> = Vec::new();
    let mut ares_ids: Vec<String> = Vec::new();
    let mut sandbox_ids: Vec<String> = Vec::new();
    let mut portcheck_ids: Vec<String> = Vec::new();
    let mut pkg_check_ids: Vec<String> = Vec::new();
    let mut pkgsrc_ids: Vec<String> = Vec::new();
    let mut roku_ids: Vec<String> = Vec::new();
    let mut kaios_ids: Vec<String> = Vec::new();
    let mut tiktok_ids: Vec<String> = Vec::new();
    let mut facebook_ids: Vec<String> = Vec::new();
    let mut fitbit_ids: Vec<String> = Vec::new();
    let mut zepp_ids: Vec<String> = Vec::new();
    let mut garmin_ids: Vec<String> = Vec::new();
    let mut deb_ids: Vec<String> = Vec::new();
    let mut rpm_ids: Vec<String> = Vec::new();
    let mut appimage_ids: Vec<String> = Vec::new();
    let mut flatpak_ids: Vec<String> = Vec::new();
    let mut snap_ids: Vec<String> = Vec::new();
    let mut appstream_ids: Vec<String> = Vec::new();
    let mut pwa_ids: Vec<String> = Vec::new();
    let mut qnx_ids: Vec<String> = Vec::new();
    let mut arxml_ids: Vec<String> = Vec::new();
    let mut cabi_ids: Vec<String> = Vec::new();
    let mut vxworks_ld_ids: Vec<String> = Vec::new();
    let mut zephyr_west_ids: Vec<String> = Vec::new();
    let mut freertos_qemu_ids: Vec<String> = Vec::new();
    let mut qnx_qemu_ids: Vec<String> = Vec::new();
    let mut zephyr_qemu_ids: Vec<String> = Vec::new();
    for id in &spec.verify {
        match verifier_for(id) {
            Some(Verifier::IosCodesign) => ios_ids.push(id.clone()),
            Some(Verifier::HapSign) => hap_sign_ids.push(id.clone()),
            Some(Verifier::HapStructure) => hap_structure_ids.push(id.clone()),
            Some(Verifier::QuickAppLint) => quickapp_lint_ids.push(id.clone()),
            Some(Verifier::WgtLint) => wgt_lint_ids.push(id.clone()),
            Some(Verifier::AresPackage) => ares_ids.push(id.clone()),
            Some(Verifier::SandboxSelfcheck) => sandbox_ids.push(id.clone()),
            Some(Verifier::Portcheck) => portcheck_ids.push(id.clone()),
            Some(Verifier::PkgCheck) => pkg_check_ids.push(id.clone()),
            Some(Verifier::PkgsrcCheck) => pkgsrc_ids.push(id.clone()),
            Some(Verifier::RokuSideload) => roku_ids.push(id.clone()),
            Some(Verifier::KaiosStructure) => kaios_ids.push(id.clone()),
            Some(Verifier::TiktokMinisStructure) => tiktok_ids.push(id.clone()),
            Some(Verifier::FacebookInstantGamesStructure) => facebook_ids.push(id.clone()),
            Some(Verifier::FitbitStructure) => fitbit_ids.push(id.clone()),
            Some(Verifier::ZeppStructure) => zepp_ids.push(id.clone()),
            Some(Verifier::GarminIqStructure) => garmin_ids.push(id.clone()),
            Some(Verifier::DebLint) => deb_ids.push(id.clone()),
            Some(Verifier::RpmLint) => rpm_ids.push(id.clone()),
            Some(Verifier::AppimageStructure) => appimage_ids.push(id.clone()),
            Some(Verifier::FlatpakLint) => flatpak_ids.push(id.clone()),
            Some(Verifier::SnapLint) => snap_ids.push(id.clone()),
            Some(Verifier::AppstreamValidate) => appstream_ids.push(id.clone()),
            Some(Verifier::PwaAudit) => pwa_ids.push(id.clone()),
            Some(Verifier::QnxImageStructure) => qnx_ids.push(id.clone()),
            Some(Verifier::ArxmlSchema) => arxml_ids.push(id.clone()),
            Some(Verifier::CAbiSymbols) => cabi_ids.push(id.clone()),
            Some(Verifier::VxWorksLd) => vxworks_ld_ids.push(id.clone()),
            Some(Verifier::ZephyrWestBuild) => zephyr_west_ids.push(id.clone()),
            Some(Verifier::FreeRtosQemuSmoke) => freertos_qemu_ids.push(id.clone()),
            Some(Verifier::QnxQemuSmoke) => qnx_qemu_ids.push(id.clone()),
            Some(Verifier::ZephyrQemuSmoke) => zephyr_qemu_ids.push(id.clone()),
            None => unserved.push(match verifier_owner(id) {
                Some(owner) => format!("{id}（{owner}）"),
                // 注册表有 id 但没人认领：如实点名到具体 id，测试保证这里在 M2 的注册表上是死路
                None => format!("{id}（归属未登记）"),
            }),
        }
    }
    if !unserved.is_empty() {
        warning(
            events,
            &format!(
                "目标 {} 的这些校验器未接入：{}",
                spec.id,
                unserved.join("；")
            ),
        );
        events.emit(&BuildEvent::Skipped {
            stage: "verify".to_string(),
            target: spec.id.clone(),
            reason: format!("这些校验器未接入：{}", unserved.join("；")),
        });
    }

    let mut checked = false;
    if !ios_ids.is_empty() {
        checked |= verify_ios(project, spec, &ios_ids, events)?;
    }
    if !hap_sign_ids.is_empty() {
        checked |= verify_hap_sign(project, spec, &hap_sign_ids, events)?;
    }
    if !hap_structure_ids.is_empty() {
        checked |= verify_hap_structure(project, spec, &hap_structure_ids, events)?;
    }
    if !quickapp_lint_ids.is_empty() {
        checked |= verify_quickapp_lint(project, spec, &quickapp_lint_ids, events)?;
    }
    if !wgt_lint_ids.is_empty() {
        checked |= verify_wgt_lint(project, spec, &wgt_lint_ids, events)?;
    }
    if !ares_ids.is_empty() {
        checked |= verify_ares_package(project, spec, &ares_ids, events)?;
    }
    if !sandbox_ids.is_empty() {
        checked |= verify_sandbox_selfcheck(project, spec, &sandbox_ids, events)?;
    }
    if !portcheck_ids.is_empty() {
        checked |= verify_ports(project, spec, &portcheck_ids, events)?;
    }
    if !pkg_check_ids.is_empty() {
        checked |= verify_pkg(project, spec, &pkg_check_ids, events)?;
    }
    if !pkgsrc_ids.is_empty() {
        checked |= verify_pkgsrc(project, spec, &pkgsrc_ids, events)?;
    }
    if !roku_ids.is_empty() {
        checked |= verify_roku_sideload(project, spec, &roku_ids, events)?;
    }
    if !kaios_ids.is_empty() {
        checked |= verify_kaios_structure(project, spec, &kaios_ids, events)?;
    }
    if !tiktok_ids.is_empty() {
        checked |= verify_tiktok_minis_structure(project, spec, &tiktok_ids, events)?;
    }
    if !facebook_ids.is_empty() {
        checked |= verify_facebook_instant_games_structure(project, spec, &facebook_ids, events)?;
    }
    if !fitbit_ids.is_empty() {
        checked |= verify_fitbit(project, spec, &fitbit_ids, events)?;
    }
    if !zepp_ids.is_empty() {
        checked |= verify_zepp(project, spec, &zepp_ids, events)?;
    }
    if !garmin_ids.is_empty() {
        checked |= verify_garmin(project, spec, &garmin_ids, events)?;
    }
    if !deb_ids.is_empty() {
        checked |= verify_deb_lint(project, spec, &deb_ids, events)?;
    }
    if !rpm_ids.is_empty() {
        checked |= verify_rpm_lint(project, spec, &rpm_ids, events)?;
    }
    if !appimage_ids.is_empty() {
        checked |= verify_appimage_structure(project, spec, &appimage_ids, events)?;
    }
    if !flatpak_ids.is_empty() {
        checked |= verify_flatpak_lint(project, spec, &flatpak_ids, events)?;
    }
    if !snap_ids.is_empty() {
        checked |= verify_snap_lint(project, spec, &snap_ids, events)?;
    }
    if !appstream_ids.is_empty() {
        checked |= verify_appstream_validate(project, spec, &appstream_ids, events)?;
    }
    if !pwa_ids.is_empty() {
        checked |= verify_pwa_audit(project, spec, &pwa_ids, events)?;
    }
    if !qnx_ids.is_empty() {
        checked |= crate::verify_embedded::verify_qnx_image(project, spec, &qnx_ids, events)?;
    }
    if !arxml_ids.is_empty() {
        checked |= crate::verify_embedded::verify_arxml_schema(project, spec, &arxml_ids, events)?;
    }
    if !cabi_ids.is_empty() {
        // 同一 verify id 覆盖五类嵌入式目标；两套实现按 staged 布局区分，按目标分发。
        checked |= if matches!(spec.id.as_str(), "vxworks" | "zephyr" | "freertos") {
            crate::verify_rtos::verify_c_abi_symbols(project, spec, &cabi_ids, events)?
        } else {
            crate::verify_embedded::verify_c_abi_symbols(project, spec, &cabi_ids, events)?
        };
    }
    if !vxworks_ld_ids.is_empty() {
        checked |= crate::verify_rtos::verify_vxworks_ld(project, spec, &vxworks_ld_ids, events)?;
    }
    if !zephyr_west_ids.is_empty() {
        checked |= crate::verify_rtos::verify_zephyr_west(project, spec, &zephyr_west_ids, events)?;
    }
    if !freertos_qemu_ids.is_empty() {
        checked |= crate::verify_freertos::verify_freertos_qemu(
            project,
            spec,
            &freertos_qemu_ids,
            events,
        )?;
    }
    if !qnx_qemu_ids.is_empty() {
        checked |= crate::verify_smoke::verify_qnx_qemu(project, spec, &qnx_qemu_ids, events)?;
    }
    if !zephyr_qemu_ids.is_empty() {
        checked |=
            crate::verify_smoke::verify_zephyr_qemu(project, spec, &zephyr_qemu_ids, events)?;
    }
    Ok(checked)
}
