//! `polypack verify --reproducible`：同输入二跑产物逐件比对。
use super::*;

/// 对单个目标做二跑比对；返回是否真的比对了（`false` = 告警跳过并已说明原因）。
pub(crate) fn compare(
    project: &Project,
    spec: &TargetSpec,
    host: Host,
    json: bool,
    events: &mut dyn EventSink,
) -> Result<bool, Diagnostic> {
    let providers = crate::providers::registry(project)?;
    if providers.get(&spec.id, &spec.package.format).is_none() {
        warning(
            events,
            &format!(
                "目标 {} 未做复现比对：无 provider（format = {}）",
                spec.id, spec.package.format
            ),
        );
        return Ok(false);
    }

    // 每一跑一个独立绝对目录；同一目标的旧证据先清掉，比对后的产物留作证据
    let root = project.root.join(".polypack").join("repro").join(&spec.id);
    std::fs::remove_dir_all(&root).ok();

    let mut runs = Vec::new();
    let mut run_dirs = Vec::new();
    for tag in ["a", "b"] {
        let out_dir = root.join(tag);
        run_dirs.push(out_dir.clone());
        // 输入组装与 package 阶段共用同一实现（同一份输入，两次独立落点）；
        // `None` = 环境性缺失，该函数已告警并清掉暂存目录，跳过本目标即可
        let Some(inputs) = crate::package::assemble_inputs(project, spec, host, &out_dir, events)?
        else {
            return Ok(false);
        };
        match crate::providers::package(&providers, spec, &inputs) {
            Ok(artifact) => {
                let Some(path) = artifact.path else {
                    return Err(Diagnostic::error(
                        Code::new(codes::E_TGT_0003.as_str()),
                        format!("目标 {} 的 provider 未落盘产物", spec.id),
                    ));
                };
                runs.push(Artifact {
                    target: artifact.target,
                    format: artifact.format,
                    path: PathBuf::from(path),
                    bytes: artifact.bytes,
                    kind: if artifact.directory {
                        ArtifactKind::Directory
                    } else {
                        ArtifactKind::File
                    },
                    notes: artifact.notes,
                });
            }
            // 宿主缺打包工具 / 输入未就绪：与 package 阶段同语义，告警跳过本目标
            Err(ProviderError::Unavailable(reason)) => {
                warning(events, &format!("目标 {} 未做复现比对：{reason}", spec.id));
                return Ok(false);
            }
            Err(other) => return Err(crate::package::provider_diagnostic(spec, other)),
        }
    }

    let (a, b) = (&runs[0], &runs[1]);
    // 签名会改写 zip 字节：已签名的产物不比字节，如实说明并跳过该件（绝不假装通过）
    if let Some(entry) = signed_entry(a).or_else(|| signed_entry(b)) {
        warning(
            events,
            &format!(
                "目标 {} 未做复现比对：产物已签名（{entry}）——签名块与时间戳会改写 zip 字节，\
                 复现比对只对未签名件成立（签名位在 T-M2-09 已接入，比对请用打包暂存目录里的未签名件）",
                spec.id
            ),
        );
        return Ok(false);
    }

    // hap-toolkit 盖章的 .rpk（zip / build.txt 带时间戳，工具无确定性开关）自身字节二跑必不同：
    // 如实说明并把它排除出逐字节比对（其余文件照比），语义同 signed 件的「绝不假装通过」
    if let Some(rpk) = stamped_rpk(&run_dirs[0]).or_else(|| stamped_rpk(&run_dirs[1])) {
        warning(
            events,
            &format!(
                "目标 {} 的 .rpk（{}）由 hap-toolkit 盖章（zip / build.txt 时间戳）——该件不参与\
                 逐字节复现比对，产物其余文件照比",
                spec.id,
                file_label(&rpk)
            ),
        );
    }

    // 声明产物之外，同目录的其余顶层文件（Android：未签名 APK + .apks）也逐件比，
    // 两者任一不一致都收敛到同一条 E_VERIFY_0001
    let compared = compare_artifacts(a, b).and_then(|digest| {
        compare_sibling_files(&run_dirs[0], &run_dirs[1], &file_label(&a.path))
            .map(|files| (digest, files))
    });
    match compared {
        Ok((digest, files)) => {
            project::report(
                "verify",
                json,
                serde_json::json!({
                    "event": "verify-reproducible",
                    "target": spec.id,
                    "format": a.format,
                    "kind": kind_name(a.kind),
                    "digest": digest,
                    "files": files,
                    "match": true,
                }),
            );
            Ok(true)
        }
        Err(problems) => {
            project::report(
                "verify",
                json,
                serde_json::json!({
                    "event": "verify-reproducible",
                    "target": spec.id,
                    "format": a.format,
                    "kind": if a.kind == b.kind { kind_name(a.kind) } else { "mismatch" },
                    "match": false,
                    "mismatches": problems,
                }),
            );
            Err(Diagnostic::error(
                codes::E_VERIFY_0001,
                format!(
                    "目标 {} 二跑产物不一致（{} 项，输入相同即应字节一致）",
                    spec.id,
                    problems.len()
                ),
            )
            .with_hint(format!(
                "不一致项：{}；证据在 {}",
                problems.join("；"),
                root.display()
            )))
        }
    }
}

/// 比对二跑产物：一致 → `Ok(摘要)`；不一致 → `Err(不一致项清单)`。
///
/// 文件产物比整串 `sha384-<base64>`；目录产物逐文件比 SRI 摘要与文件集
/// （缺失 / 摘要不符 / 清单外新增），汇总摘要取「路径 + 摘要」行的 SRI（稳定序）。
pub(crate) fn compare_artifacts(a: &Artifact, b: &Artifact) -> Result<String, Vec<String>> {
    match (a.kind, b.kind) {
        (ArtifactKind::File, ArtifactKind::File) => {
            let digest_a = match digest_of_file(&a.path) {
                Ok(digest) => digest,
                Err(err) => return Err(vec![err]),
            };
            let digest_b = match digest_of_file(&b.path) {
                Ok(digest) => digest,
                Err(err) => return Err(vec![err]),
            };
            if digest_a == digest_b {
                Ok(digest_a)
            } else {
                Err(vec![format!(
                    "{} 与 {} 内容不同：a {digest_a}，b {digest_b}",
                    a.path.display(),
                    b.path.display()
                )])
            }
        }
        (ArtifactKind::Directory, ArtifactKind::Directory) => {
            let manifest_a = match polypack_bundle::sri::manifest_of(&a.path) {
                Ok(manifest) => manifest,
                Err(err) => return Err(vec![format!("读取 a 清单失败：{err}")]),
            };
            let manifest_b = match polypack_bundle::sri::manifest_of(&b.path) {
                Ok(manifest) => manifest,
                Err(err) => return Err(vec![format!("读取 b 清单失败：{err}")]),
            };
            // hap-toolkit 盖章件（`*.rpk` 内嵌时间戳）不参与逐字节比对（调用侧已告警说明）
            let stamped = |path: &str| path.ends_with(".rpk");
            let mut problems = Vec::new();
            for (path, entry) in &manifest_a.files {
                if stamped(path) {
                    continue;
                }
                match manifest_b.files.get(path) {
                    None => problems.push(format!("b 缺失: {path}")),
                    Some(found) if found.integrity != entry.integrity => problems.push(format!(
                        "摘要不符: {path}（a {}，b {}）",
                        entry.integrity, found.integrity
                    )),
                    Some(_) => {}
                }
            }
            for path in manifest_b.files.keys() {
                if !stamped(path) && !manifest_a.files.contains_key(path) {
                    problems.push(format!("b 清单外新增: {path}"));
                }
            }
            if !problems.is_empty() {
                return Err(problems);
            }
            let canonical: String = manifest_a
                .files
                .iter()
                .filter(|(path, _)| !stamped(path))
                .map(|(path, entry)| format!("{path} {}\n", entry.integrity))
                .collect();
            Ok(polypack_bundle::sri::integrity_of(canonical.as_bytes()))
        }
        (kind_a, kind_b) => Err(vec![format!(
            "产物形态不一致：a {:?}，b {:?}",
            kind_a, kind_b
        )]),
    }
}

/// 二跑目录里的其余产物逐件比（返回已比对的文件名，稳定序）。
///
/// 打包器常把一次构建拆成多件落盘（Android：未签名 APK + AAB + .apks），只比「声明的产物」
/// 会漏掉同目录的其余件。只取顶层**文件**：顶层目录是暂存中间物（`.stage`），里面的绝对路径
/// 随落点变，比了必假红。`declared` 是已单独比过的声明产物名，跳过以免重复。
pub(crate) fn compare_sibling_files(
    dir_a: &Path,
    dir_b: &Path,
    declared: &str,
) -> Result<Vec<String>, Vec<String>> {
    /// 顶层文件（名 + 路径，按名排序）。
    fn top_files(dir: &Path, declared: &str) -> Result<Vec<(String, PathBuf)>, String> {
        let entries =
            std::fs::read_dir(dir).map_err(|err| format!("{} 读取失败：{err}", dir.display()))?;
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|err| format!("{} 读取失败：{err}", dir.display()))?;
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == declared {
                continue;
            }
            files.push((name, entry.path()));
        }
        files.sort();
        Ok(files)
    }

    let (files_a, files_b) = match (top_files(dir_a, declared), top_files(dir_b, declared)) {
        (Ok(files_a), Ok(files_b)) => (files_a, files_b),
        (Err(err), _) | (_, Err(err)) => return Err(vec![err]),
    };
    let mut compared = Vec::new();
    let mut problems = Vec::new();
    for (name, path_a) in &files_a {
        match files_b.iter().find(|(other, _)| other == name) {
            None => problems.push(format!("b 缺失: {name}")),
            Some((_, path_b)) => match (digest_of_file(path_a), digest_of_file(path_b)) {
                (Ok(digest_a), Ok(digest_b)) if digest_a == digest_b => compared.push(name.clone()),
                (Ok(digest_a), Ok(digest_b)) => {
                    problems.push(format!("摘要不符: {name}（a {digest_a}，b {digest_b}）"));
                }
                (Err(err), _) | (_, Err(err)) => problems.push(err),
            },
        }
    }
    for (name, _) in &files_b {
        if !files_a.iter().any(|(other, _)| other == name) {
            problems.push(format!("b 清单外新增: {name}"));
        }
    }
    if problems.is_empty() {
        Ok(compared)
    } else {
        Err(problems)
    }
}

/// 文件产物的 SRI 摘要（失败返回人读原因，进不一致清单）。
pub(crate) fn digest_of_file(path: &Path) -> Result<String, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(polypack_bundle::sri::integrity_of(&bytes)),
        Err(err) => Err(format!("{} 读取失败：{err}", file_label(path))),
    }
}

/// zip 产物里的签名块条目（`META-INF/*.SF|*.RSA|*.DSA|*.EC`）；非 zip / 未签名 → `None`。
pub(crate) fn signed_entry(artifact: &Artifact) -> Option<String> {
    if artifact.kind != ArtifactKind::File {
        return None;
    }
    let names = polypack_bundle::zipwrite::entry_names(&artifact.path).ok()?;
    names.into_iter().find(|name| {
        let upper = name.to_ascii_uppercase();
        upper.starts_with("META-INF/")
            && SIGNATURE_EXTENSIONS
                .iter()
                .any(|extension| upper.ends_with(extension))
    })
}

/// 二跑产物目录里的 `.rpk`（hap-toolkit 盖章件；浅扫已知落点 `<dir>/miniapp/dist/`）。
pub(crate) fn stamped_rpk(dir: &Path) -> Option<PathBuf> {
    let dist = dir.join(MINIAPP_DIR).join(DIST_DIR);
    let mut found: Vec<PathBuf> = std::fs::read_dir(&dist)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rpk"))
        .collect();
    found.sort();
    found.pop()
}
