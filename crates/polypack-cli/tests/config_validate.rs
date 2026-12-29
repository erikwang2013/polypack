//! 共享契约验收：`polypack config validate --json`（sidecar-protocol §4.5）。
//!
//! 覆盖：合法配置单行事件（退出 0）、解析失败（退出 1 + E_CFG_*）、未知目标（E_TGT_0001）、
//! 当前宿主不可达目标（配置仍合法，目标 reachable=false + reason）、人读模式错误退出；
//! 工作区根配置校验（成员列表 / 成员缺失 / 成员配置非法）、字段语义校验（package 身份 /
//! framework / 目标 format 类型与 provider 支持）、插件签名成对校验。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// 临时目录；drop 即递归删除。
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("临时目录可创建");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write_config(&self, content: &str) {
        std::fs::write(self.path.join("polypack.toml"), content).expect("写 polypack.toml");
    }

    fn write_member_config(&self, relative: &str, content: &str) {
        let dir = self.path.join(relative);
        std::fs::create_dir_all(&dir).expect("建成员目录");
        std::fs::write(dir.join("polypack.toml"), content).expect("写成员 polypack.toml");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn polypack(args: &[&str], cwd: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_polypack"))
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("polypack 可执行")
}

fn stdout_lines(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// 跑 `config validate --json`，断言 stdout 恰好一行合法 JSON。
fn validate_json(args: &[&str], dir: &Path) -> (Output, serde_json::Value) {
    let out = polypack(args, dir);
    let lines = stdout_lines(&out);
    assert_eq!(lines.len(), 1, "JSON 模式 stdout 恰好一行：{lines:?}");
    let report = serde_json::from_str(&lines[0]).expect("config_validate 报告是合法 JSON 行");
    (out, report)
}

#[test]
fn config_validate_valid_config_reports_package_and_targets() {
    let project = TempDir::new("cfg-valid");
    project.write_config(
        r#"schema = 1

[package]
name = "demo-app"
version = "1.2.3"

[ui]
framework = "react"
entry = "ui/index.html"

[core]
crate = "core"

[targets.linux]
format = "appimage"

[targets.web]
format = "static-site"
"#,
    );
    let (out, report) = validate_json(
        &["config", "validate", "--json", "--config", "polypack.toml"],
        project.path(),
    );
    assert_eq!(out.status.code(), Some(0), "合法配置应退出 0：{report}");
    assert_eq!(report["event"], "config_validate");
    assert_eq!(report["valid"], true);
    assert_eq!(report["package"]["name"], "demo-app");
    assert_eq!(report["package"]["version"], "1.2.3");
    let config = report["config"].as_str().expect("config 为字符串");
    assert!(
        Path::new(config).is_absolute(),
        "config 须为绝对路径：{config}"
    );
    assert!(
        config.ends_with("polypack.toml"),
        "config 指向 polypack.toml：{config}"
    );
    let targets = report["targets"].as_array().expect("targets 数组");
    let find = |id: &str| {
        targets
            .iter()
            .find(|item| item["id"] == id)
            .unwrap_or_else(|| panic!("缺目标 {id}：{report}"))
    };
    assert_eq!(find("web")["reachable"], true, "web 应可达：{report}");
    let linux = find("linux");
    // linux 目标仅声明 Linux 宿主：其他宿主 CI 上不可达，但配置仍合法
    assert_eq!(
        linux["reachable"],
        cfg!(target_os = "linux"),
        "linux 可达性应与当前宿主一致：{linux}"
    );
    if !cfg!(target_os = "linux") {
        assert!(
            linux["reason"]
                .as_str()
                .is_some_and(|reason| !reason.is_empty()),
            "不可达目标须带非空 reason：{linux}"
        );
    }
    assert_eq!(report["errors"].as_array().map(Vec::len), Some(0));
}

#[test]
fn config_validate_invalid_toml_reports_config_error() {
    let project = TempDir::new("cfg-bad-toml");
    project.write_config("schema = 1\n[package\n");
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "非法配置应退出 1：{report}");
    assert_eq!(report["valid"], false);
    assert_eq!(report["package"]["name"], "");
    assert_eq!(report["package"]["version"], "");
    assert_eq!(report["targets"].as_array().map(Vec::len), Some(0));
    assert!(
        report["config"]
            .as_str()
            .is_some_and(|config| Path::new(config).is_absolute()),
        "解析失败时 config 仍为绝对路径：{report}"
    );
    let errors = report["errors"].as_array().expect("errors 数组");
    assert_eq!(errors.len(), 1, "解析失败应只有一条错误：{report}");
    assert!(
        errors[0]["code"]
            .as_str()
            .is_some_and(|code| code.starts_with("polypack::E_CFG_")),
        "错误码应为 config 域：{}",
        errors[0]["code"]
    );
}

#[test]
fn config_validate_unknown_target_is_invalid() {
    let project = TempDir::new("cfg-unknown");
    project.write_config(
        r#"schema = 1

[package]
name = "demo-app"
version = "0.1.0"

[ui]
framework = "react"
entry = "ui/index.html"

[core]
crate = "core"

[targets.not-a-target]
format = "zip"
"#,
    );
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "未知目标应退出 1：{report}");
    assert_eq!(report["valid"], false);
    let errors = report["errors"].as_array().expect("errors 数组");
    assert_eq!(
        errors
            .iter()
            .filter(|error| error["code"] == "polypack::E_TGT_0001")
            .count(),
        1,
        "未知目标只应报一次 E_TGT_0001：{report}"
    );
    let targets = report["targets"].as_array().expect("targets 数组");
    assert_eq!(targets.len(), 1, "仅声明一个目标：{report}");
    assert_eq!(targets[0]["id"], "not-a-target");
    assert_eq!(targets[0]["reachable"], false);
    assert_eq!(targets[0]["reason"], "目标不存在");
}

#[test]
fn config_validate_unreachable_target_is_valid_but_flagged() {
    let target = if cfg!(target_os = "linux") {
        "ios"
    } else if cfg!(target_os = "macos") {
        "windows"
    } else {
        "macos"
    };
    let project = TempDir::new("cfg-unreachable");
    project.write_config(&format!(
        r#"schema = 1

[package]
name = "demo-app"
version = "0.1.0"

[ui]
framework = "react"
entry = "ui/index.html"

[core]
crate = "core"

[targets.{target}]
"#
    ));
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(
        out.status.code(),
        Some(0),
        "不可达目标不使配置非法：{report}"
    );
    assert_eq!(report["valid"], true);
    assert_eq!(report["errors"].as_array().map(Vec::len), Some(0));
    let targets = report["targets"].as_array().expect("targets 数组");
    assert_eq!(targets.len(), 1, "仅声明一个目标：{report}");
    assert_eq!(targets[0]["id"], target);
    assert_eq!(targets[0]["reachable"], false);
    assert!(
        targets[0]["reason"]
            .as_str()
            .is_some_and(|reason| !reason.is_empty()),
        "不可达目标须带非空 reason：{report}"
    );
}

#[test]
fn config_validate_human_mode_reports_errors_and_exits_one() {
    let project = TempDir::new("cfg-human");
    project.write_config("schema = 1\n[package\n");
    let out = polypack(&["config", "validate"], project.path());
    assert_eq!(out.status.code(), Some(1), "人读模式非法配置应退出 1");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("config validate"),
        "人读输出应有摘要：{stdout}"
    );
    assert!(stdout.contains("不合法"), "人读输出应标明不合法：{stdout}");
    assert!(
        stdout.contains("polypack::E_CFG_0002"),
        "人读输出应包含错误诊断：{stdout}"
    );
}

/// 合法成员应用配置（工作区成员与语义校验测试共用）。
const VALID_APP_CONFIG: &str = r#"schema = 1

[package]
name = "demo-app"
version = "1.2.3"

[ui]
framework = "react"
entry = "ui/index.html"

[core]
crate = "core"

[targets.web]
format = "static-site"
"#;

#[test]
fn config_validate_valid_workspace_root_reports_members() {
    let project = TempDir::new("cfg-ws-valid");
    project.write_config("schema = 1\n\n[workspace]\nmembers = [\"apps/a\"]\n");
    project.write_member_config("apps/a", VALID_APP_CONFIG);
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(out.status.code(), Some(0), "合法工作区应退出 0：{report}");
    assert_eq!(report["valid"], true);
    assert_eq!(report["package"]["name"], "");
    assert_eq!(report["package"]["version"], "");
    assert_eq!(report["targets"].as_array().map(Vec::len), Some(0));
    assert_eq!(report["errors"].as_array().map(Vec::len), Some(0));
    let config = report["config"].as_str().expect("config 为字符串");
    assert!(
        Path::new(config).is_absolute(),
        "config 须为绝对路径：{config}"
    );
    let members = report["workspace"]["members"]
        .as_array()
        .expect("workspace.members 数组");
    assert_eq!(members.len(), 1, "工作区成员数：{report}");
    assert_eq!(members[0]["id"], "a");
    let path = members[0]["path"].as_str().expect("成员 path 为字符串");
    assert!(
        Path::new(path).is_absolute(),
        "成员 path 应为绝对路径：{path}"
    );
    assert!(
        Path::new(path).ends_with("apps/a"),
        "成员 path 指向成员目录：{path}"
    );
}

#[test]
fn config_validate_workspace_missing_member_dir_reports_ws_error() {
    let project = TempDir::new("cfg-ws-missing");
    project.write_config("schema = 1\n\n[workspace]\nmembers = [\"apps/missing\"]\n");
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "成员缺失应退出 1：{report}");
    assert_eq!(report["valid"], false);
    assert_eq!(report["package"]["name"], "");
    assert_eq!(report["targets"].as_array().map(Vec::len), Some(0));
    let errors = report["errors"].as_array().expect("errors 数组");
    assert!(
        errors
            .iter()
            .any(|error| error["code"] == "polypack::E_WS_0002"),
        "缺成员目录应报 E_WS_0002：{report}"
    );
}

#[test]
fn config_validate_workspace_invalid_member_config_reports_cfg_error() {
    let project = TempDir::new("cfg-ws-bad-member");
    project.write_config("schema = 1\n\n[workspace]\nmembers = [\"apps/a\"]\n");
    project.write_member_config("apps/a", "schema = 1\n[package\n");
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "成员配置非法应退出 1：{report}");
    assert_eq!(report["valid"], false);
    assert_eq!(report["targets"].as_array().map(Vec::len), Some(0));
    let errors = report["errors"].as_array().expect("errors 数组");
    assert!(
        errors
            .iter()
            .any(|error| error["code"] == "polypack::E_CFG_0002"),
        "成员配置非法应报 E_CFG_0002：{report}"
    );
}

#[test]
fn config_validate_rejects_invalid_package_identity() {
    let project = TempDir::new("cfg-bad-version");
    project.write_config(&VALID_APP_CONFIG.replace("1.2.3", "not-semver"));
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "非法版本应退出 1：{report}");
    assert_eq!(report["valid"], false);
    assert!(
        report["errors"].as_array().is_some_and(|errors| errors
            .iter()
            .any(|error| error["code"] == "polypack::E_CFG_0002")),
        "非法版本应报 E_CFG_0002：{report}"
    );

    let bad_name = TempDir::new("cfg-bad-name");
    bad_name.write_config(&VALID_APP_CONFIG.replace("name = \"demo-app\"", "name = \"-bad/name\""));
    let (out, report) = validate_json(&["config", "validate", "--json"], bad_name.path());
    assert_eq!(out.status.code(), Some(1), "非法名称应退出 1：{report}");
    assert_eq!(report["valid"], false);
    assert!(
        report["errors"].as_array().is_some_and(|errors| errors
            .iter()
            .any(|error| error["code"] == "polypack::E_CFG_0002")),
        "非法名称应报 E_CFG_0002：{report}"
    );
}

#[test]
fn config_validate_rejects_unknown_framework_and_empty_fields() {
    let project = TempDir::new("cfg-bad-framework");
    project
        .write_config(&VALID_APP_CONFIG.replace("framework = \"react\"", "framework = \"bogus\""));
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(
        out.status.code(),
        Some(1),
        "未知 framework 应退出 1：{report}"
    );
    assert_eq!(report["valid"], false);
    assert!(
        report["errors"].as_array().is_some_and(|errors| errors
            .iter()
            .any(|error| error["code"] == "polypack::E_CFG_0002")),
        "未知 framework 应报 E_CFG_0002：{report}"
    );

    let empty = TempDir::new("cfg-empty-fields");
    let content = VALID_APP_CONFIG
        .replace("entry = \"ui/index.html\"", "entry = \"\"")
        .replace("crate = \"core\"", "crate = \"\"");
    empty.write_config(&content);
    let (out, report) = validate_json(&["config", "validate", "--json"], empty.path());
    assert_eq!(
        out.status.code(),
        Some(1),
        "空 entry/crate 应退出 1：{report}"
    );
    assert_eq!(report["valid"], false);
    let cfg_errors = report["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .filter(|error| error["code"] == "polypack::E_CFG_0002")
                .count()
        })
        .unwrap_or(0);
    assert!(
        cfg_errors >= 2,
        "空 entry 与 crate 各报一条 E_CFG_0002：{report}"
    );
}

#[test]
fn config_validate_rejects_unsupported_format_on_reachable_target() {
    let project = TempDir::new("cfg-bad-format");
    project.write_config(&VALID_APP_CONFIG.replace("static-site", "bogus"));
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "不支持的格式应退出 1：{report}");
    assert_eq!(report["valid"], false);
    let errors = report["errors"].as_array().expect("errors 数组");
    assert!(
        errors.iter().any(|error| {
            error["code"] == "polypack::E_TGT_0003"
                && error["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("web") && message.contains("bogus"))
        }),
        "不支持的格式应报 E_TGT_0003：{report}"
    );
}

#[test]
fn config_validate_rejects_malformed_format_on_unreachable_target() {
    let target = if cfg!(target_os = "linux") {
        "ios"
    } else if cfg!(target_os = "macos") {
        "windows"
    } else {
        "macos"
    };
    let project = TempDir::new("cfg-bad-format-type");
    project.write_config(&format!(
        r#"schema = 1

[package]
name = "demo-app"
version = "0.1.0"

[ui]
framework = "react"
entry = "ui/index.html"

[core]
crate = "core"

[targets.{target}]
format = 42
"#
    ));
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(
        out.status.code(),
        Some(1),
        "非字符串 format 应退出 1：{report}"
    );
    assert_eq!(report["valid"], false);
    let errors = report["errors"].as_array().expect("errors 数组");
    assert!(
        errors.iter().any(|error| {
            error["code"] == "polypack::E_TGT_0003"
                && error["message"]
                    .as_str()
                    .is_some_and(|message| message.contains("必须是字符串"))
        }),
        "非字符串 format 应报 E_TGT_0003：{report}"
    );
    let targets = report["targets"].as_array().expect("targets 数组");
    assert_eq!(
        targets[0]["reachable"], false,
        "不可达目标仍计入报告：{report}"
    );
}

#[test]
fn config_validate_checks_plugin_pairing_even_with_unknown_target() {
    let project = TempDir::new("cfg-plugin-pairing");
    project.write_config(
        r#"schema = 1

[package]
name = "demo-app"
version = "0.1.0"

[ui]
framework = "react"
entry = "ui/index.html"

[core]
crate = "core"

[targets.not-a-target]
format = "zip"

[[plugins]]
id = "acme"
path = "acme.wasm"
signature = "acme.sig"
"#,
    );
    let (out, report) = validate_json(&["config", "validate", "--json"], project.path());
    assert_eq!(
        out.status.code(),
        Some(1),
        "插件签名不成对应退出 1：{report}"
    );
    assert_eq!(report["valid"], false);
    let errors = report["errors"].as_array().expect("errors 数组");
    assert!(
        errors
            .iter()
            .any(|error| error["code"] == "polypack::E_PLUGIN_0008"),
        "未知目标存在时仍应校验插件 signature/trust_root 成对：{report}"
    );
    assert!(
        errors
            .iter()
            .any(|error| error["code"] == "polypack::E_TGT_0001"),
        "未知目标应报 E_TGT_0001：{report}"
    );
}
