//! 构建参数与「等效命令」（纯函数）：profile、工作区成员选择与目标列表。

use std::path::Path;

/// 构建请求（对应 `polypack build` 参数）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildPlan {
    pub config: String,
    /// `local` 或 `ci`。
    pub profile: String,
    /// 具体目标 id；`all_reachable` 为 true 时忽略。
    pub targets: Vec<String>,
    /// 等价 `--target all`（全部可达目标，排除项由 sidecar 的 `planned.excluded` 回报）。
    pub all_reachable: bool,
    /// 工作区：`--workspace` 构建全部成员。
    pub workspace: bool,
    /// 工作区：`--app <id>` 只构建某个成员。
    pub app: Option<String>,
}

/// 构造 `polypack build ...` 参数（不含程序名）。
pub fn build_args(plan: &BuildPlan) -> Vec<String> {
    let mut args = vec![
        "build".to_string(),
        "--config".to_string(),
        plan.config.clone(),
    ];
    if let Some(app) = plan.app.as_ref().filter(|app| !app.trim().is_empty()) {
        args.push("--app".to_string());
        args.push(app.clone());
    } else if plan.workspace {
        args.push("--workspace".to_string());
    }
    if plan.all_reachable {
        args.push("--target".to_string());
        args.push("all".to_string());
    } else {
        for target in &plan.targets {
            if !target.trim().is_empty() {
                args.push("--target".to_string());
                args.push(target.clone());
            }
        }
    }
    let profile = if plan.profile.trim().is_empty() {
        "local"
    } else {
        plan.profile.trim()
    };
    args.push("--profile".to_string());
    args.push(profile.to_string());
    args
}

/// 完整可复制的等效命令：`polypack <args>`（必要时单引号转义）。
pub fn equivalent_command(plan: &BuildPlan) -> String {
    let mut parts = vec!["polypack".to_string()];
    parts.extend(build_args(plan).into_iter().map(|arg| shell_quote(&arg)));
    parts.join(" ")
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "_./:=@+-".contains(ch))
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// 工作区成员 id：取原始路径最后一段（与 CLI 成员 id 口径一致）。
pub fn workspace_member_id(raw: &str) -> String {
    raw.trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .to_string()
}

/// 成员的 `polypack.toml` 路径；非法成员（越界 / 符号链接逃逸 / 缺失）返回 `None`。
pub fn member_config_path(root: &Path, raw: &str) -> Option<std::path::PathBuf> {
    crate::workspace::resolve_member(root, raw)
        .ok()
        .map(|dir| dir.join("polypack.toml"))
}

/// 读取成员配置文件里声明的目标（文件缺失 / 解析失败返回空）。
pub fn member_declared_targets(root: &Path, raw: &str) -> Vec<String> {
    let Some(path) = member_config_path(root, raw) else {
        return Vec::new();
    };
    let Ok(doc) = crate::project_edit::ProjectDoc::load(&path) else {
        return Vec::new();
    };
    doc.declared_targets()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_args_cover_normal_app_targets_profile_and_all() {
        let plan = BuildPlan {
            config: "/work/demo/polypack.toml".into(),
            profile: "local".into(),
            targets: vec!["linux".into(), "web".into()],
            all_reachable: false,
            workspace: false,
            app: None,
        };
        assert_eq!(
            build_args(&plan),
            vec![
                "build",
                "--config",
                "/work/demo/polypack.toml",
                "--target",
                "linux",
                "--target",
                "web",
                "--profile",
                "local"
            ]
        );
        let mut ci = plan.clone();
        ci.profile = "ci".into();
        assert!(build_args(&ci).ends_with(&["--profile".into(), "ci".into()]));
        let mut all = plan.clone();
        all.all_reachable = true;
        all.targets = vec!["linux".into()];
        assert_eq!(
            build_args(&all),
            vec![
                "build",
                "--config",
                "/work/demo/polypack.toml",
                "--target",
                "all",
                "--profile",
                "local"
            ]
        );
    }

    #[test]
    fn build_args_cover_workspace_and_member_app() {
        let workspace = BuildPlan {
            config: "/w/polypack.toml".into(),
            profile: "local".into(),
            all_reachable: true,
            workspace: true,
            ..Default::default()
        };
        assert_eq!(
            build_args(&workspace),
            vec![
                "build",
                "--config",
                "/w/polypack.toml",
                "--workspace",
                "--target",
                "all",
                "--profile",
                "local"
            ]
        );
        let member = BuildPlan {
            config: "/w/polypack.toml".into(),
            profile: "ci".into(),
            targets: vec!["web".into()],
            workspace: true,
            app: Some("webapp".into()),
            ..Default::default()
        };
        let args = build_args(&member);
        assert!(args.contains(&"--app".to_string()));
        assert!(!args.contains(&"--workspace".to_string()));
        assert_eq!(
            args.windows(2).find(|pair| pair[0] == "--app").unwrap()[1],
            "webapp"
        );
    }

    #[test]
    fn equivalent_command_quotes_spaces_and_defaults_profile() {
        let plan = BuildPlan {
            config: "/work/my app/polypack.toml".into(),
            targets: vec!["linux".into()],
            ..Default::default()
        };
        assert_eq!(
            equivalent_command(&plan),
            "polypack build --config '/work/my app/polypack.toml' --target linux --profile local"
        );
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn workspace_member_ids_and_targets_from_config() {
        assert_eq!(workspace_member_id("apps/a/"), "a");
        assert_eq!(workspace_member_id("apps\\b"), "b");
        let root = std::env::temp_dir().join(format!("polypack-gtk-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let member = root.join("apps/demo");
        std::fs::create_dir_all(&member).unwrap();
        std::fs::write(
            member.join("polypack.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n[targets.linux]\nformat = \"deb\"\n[targets.web]\n",
        )
        .unwrap();
        assert_eq!(
            member_declared_targets(&root, "apps/demo"),
            vec!["linux".to_string(), "web".to_string()]
        );
        assert!(member_declared_targets(&root, "apps/missing").is_empty());
        let outside =
            std::env::temp_dir().join(format!("polypack-gtk-plan-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        assert!(member_config_path(&root, "../outside").is_none());
        assert!(member_config_path(&root, &outside.to_string_lossy()).is_none());
        assert!(member_config_path(&root, "link").is_none());
        assert_eq!(
            member_config_path(&root, "apps/demo"),
            Some(member.join("polypack.toml"))
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
