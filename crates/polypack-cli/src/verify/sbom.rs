//! `polypack verify --sbom`：为暂存产物生成 SPDX / CycloneDX / provenance 三件套。
use super::*;

// ---------------------------------------------------------------- SBOM（--sbom）

/// `--sbom`：为每个有暂存产物的入选目标生成三件套；返回真的写了 SBOM 的目标数。
///
/// 不要求目标有「已接入的校验器」：SBOM 记录的是产物本身；但目标必须已 `polypack build`
/// （暂存目录有最终产物），缺产物按跳过处理并如实告警，与 verify 的跳过语义一致。
pub(crate) fn generate_sboms(
    project: &Project,
    job: &JobSpec,
    host: Host,
    events: &mut dyn EventSink,
) -> Result<usize, StageError> {
    let mut documented = 0usize;
    for spec in &job.targets {
        if !spec.hosts.contains(&host) {
            continue;
        }
        let staged = project::app_packages_root(project).join(&spec.id);
        let artifacts = staged_artifacts(&staged, &spec.package.format);
        if artifacts.is_empty() {
            warning(
                events,
                &format!(
                    "目标 {} 未生成 SBOM：{} 下没有暂存产物（先跑 polypack build；缺产物按跳过处理）",
                    spec.id,
                    staged.display()
                ),
            );
            events.emit(&BuildEvent::Skipped {
                stage: "verify".to_string(),
                target: spec.id.clone(),
                reason: "没有暂存产物（先跑 polypack build；缺产物按跳过处理）".to_string(),
            });
            continue;
        }
        let target_spec = serde_json::to_string(spec)
            .map_err(|err| sbom_failure(&spec.id, format!("目标声明序列化失败：{err}")))?;
        let context = crate::sbom::Context::load(crate::sbom::Inputs {
            project_root: &project.root,
            core_crate: &project.config.core.crate_path,
            name: &project.config.package.name,
            version: &project.config.package.version,
            target: &spec.id,
            target_spec: &target_spec,
            profile: match job.profile {
                Profile::Ci => "ci",
                Profile::Local => "local",
            },
            invocation: &format!("polypack verify --sbom --target {}", spec.id),
        })
        .map_err(|err| sbom_failure(&spec.id, err.to_string()))?;
        let out_dir = project.root.join(".polypack").join("sbom").join(&spec.id);
        let set_digest = crate::sbom::digest_for_artifacts(&artifacts)
            .map_err(|err| sbom_failure(&spec.id, err.to_string()))?;
        for artifact in &artifacts {
            let outputs = context
                .generate(artifact, &out_dir)
                .map_err(|err| sbom_failure(&spec.id, err.to_string()))?;
            warning(
                events,
                &format!(
                    "目标 {} 的 SBOM 已写入 {} / {} / {}（产物 {}，blake3 {}）",
                    spec.id,
                    outputs.spdx.display(),
                    outputs.cdx.display(),
                    outputs.provenance.display(),
                    artifact.display(),
                    outputs.artifact_blake3
                ),
            );
        }
        warning(
            events,
            &format!(
                "目标 {} 的 SBOM 产物集合摘要：{set_digest}（{} 个产物；供 release 回执复用）",
                spec.id,
                artifacts.len()
            ),
        );
        for checker in ["sbom-spdx", "sbom-cyclonedx", "sbom-provenance"] {
            events.emit(&BuildEvent::Verified {
                checker: checker.to_string(),
                ok: true,
                target: Some(spec.id.clone()),
            });
        }
        documented += 1;
    }
    Ok(documented)
}

/// 暂存目录里可识别的最终产物（安装包 / 静态站 / iOS .app），不把图标等中间件当产物。
pub(crate) fn staged_artifacts(staged: &Path, format: &str) -> Vec<PathBuf> {
    const EXTENSIONS: [&str; 24] = [
        "apk", "aab", "apks", "zip", "ipa", "hap", "wgt", "ipk", "rpk", "fba", "zab", "iq", "deb",
        "rpm", "appimage", "flatpak", "snap", "msi", "nsis", "dmg", "app", "pwa", "pkg", "bin",
    ];
    let mut artifacts = Vec::new();
    let Ok(entries) = std::fs::read_dir(staged) else {
        return artifacts;
    };
    let format = format.to_ascii_lowercase();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if path.is_file() {
            let extension = path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if extension == format || EXTENSIONS.contains(&extension.as_str()) {
                artifacts.push(path);
            }
        } else if name == "export" {
            artifacts.extend(children_with_ext(&path.join("Payload"), "app"));
        } else if name == "dist" && !path.join("index.html").is_file() {
            artifacts.extend(children_with_ext(&path, "rpk"));
        } else if name == "site"
            || path.join("index.html").is_file()
            || name.ends_with(".app")
            || name.ends_with(".appdir")
        {
            artifacts.push(path);
        }
    }
    artifacts.sort();
    artifacts
}

pub(crate) fn children_with_ext(dir: &Path, extension: &str) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some(extension))
        .collect()
}

/// SBOM 生成失败 → 稳定诊断（E_VERIFY_0003；不降级成静默跳过）。
pub(crate) fn sbom_failure(target: &str, message: String) -> StageError {
    Diagnostic::error(
        codes::E_VERIFY_0003,
        format!("目标 {target} 生成 SBOM 失败：{message}"),
    )
    .with_hint(
        "SBOM 依赖 Cargo.lock 与 cargo metadata --locked（离线）；先跑 polypack build 再重试",
    )
    .into()
}
