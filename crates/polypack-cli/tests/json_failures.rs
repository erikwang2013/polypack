//! `--json` 全局失败事件（sidecar-protocol §1.5）：`Err(diagnostic)` 时 stdout 追加一条
//! `{"event":"failed","command":...,"code":...,"message":...,"hint"?:...}`，stderr 诊断照旧。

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

/// 成功的 `init --json` 仍只输出单行 `init` 事件。
#[test]
fn init_json_success_is_unchanged() {
    let project = TempDir::new("json-ok");
    let out = polypack(&["init", "--json"], project.path());
    assert!(
        out.status.success(),
        "首次 init --json 应成功：{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines = stdout_lines(&out);
    assert_eq!(lines.len(), 1, "JSON 模式 stdout 恰好一行：{lines:?}");
    let event: serde_json::Value = serde_json::from_str(&lines[0]).expect("init 事件为合法 JSON");
    assert_eq!(event["event"], "init");
}

/// 二次 `init --json` 失败：stdout 恰一条全局 `failed`，stderr 仍有诊断与退出码 1。
#[test]
fn init_json_failure_emits_single_global_failed_event() {
    let project = TempDir::new("json-fail");
    assert!(
        polypack(&["init", "--json"], project.path())
            .status
            .success(),
        "首次 init 应成功"
    );

    let out = polypack(&["init", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "二次 init 应退出 1");

    let lines = stdout_lines(&out);
    assert_eq!(lines.len(), 1, "失败时 stdout 恰一行 JSON：{lines:?}");
    let event: serde_json::Value = serde_json::from_str(&lines[0]).expect("失败事件为合法 JSON");
    assert_eq!(event["event"], "failed");
    assert_eq!(event["command"], "init");
    let code = event["code"].as_str().expect("code 为字符串");
    assert!(code.starts_with("polypack::E_"), "稳定错误码前缀：{code}");
    assert!(
        event["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty()),
        "message 非空：{event}"
    );
    assert!(
        event["hint"].is_string(),
        "全局 failed 事件带 hint：{event}"
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("[{code}]")),
        "stderr 仍保留原诊断：{stderr}"
    );

    // 非 JSON 模式不输出全局失败事件，行为不变。
    let human = polypack(&["init"], project.path());
    assert_eq!(human.status.code(), Some(1));
    assert!(
        !String::from_utf8_lossy(&human.stdout).contains("\"event\":\"failed\""),
        "非 JSON 模式不得输出 JSON 事件"
    );
    assert!(String::from_utf8_lossy(&human.stderr).contains("[polypack::E_INIT_0001]"));
}

/// `config validate` 非法返回 `Ok(1)`：只发 `config_validate`，不得再追加全局 `failed`。
#[test]
fn config_validate_invalid_does_not_emit_global_failed() {
    let project = TempDir::new("json-cfg");
    std::fs::write(project.path().join("polypack.toml"), "schema = [broken").expect("写坏配置");
    let out = polypack(
        &["config", "validate", "--json", "--config", "polypack.toml"],
        project.path(),
    );
    assert_eq!(out.status.code(), Some(1), "非法配置应退出 1");
    let lines = stdout_lines(&out);
    assert_eq!(lines.len(), 1, "stdout 仅 config_validate 一行：{lines:?}");
    let event: serde_json::Value = serde_json::from_str(&lines[0]).expect("报告为合法 JSON");
    assert_eq!(event["event"], "config_validate");
    assert_eq!(event["valid"], false);
}

/// 其他命令（`build` 缺配置）同样由全局 `failed` 事件带出命令 id 与诊断。
#[test]
fn build_missing_config_emits_global_failed_with_command() {
    let project = TempDir::new("json-build");
    let out = polypack(&["build", "--json"], project.path());
    assert_eq!(out.status.code(), Some(1), "缺配置应退出 1");
    let lines = stdout_lines(&out);
    assert_eq!(lines.len(), 1, "stdout 恰一行 failed：{lines:?}");
    let event: serde_json::Value = serde_json::from_str(&lines[0]).expect("失败事件为合法 JSON");
    assert_eq!(event["event"], "failed");
    assert_eq!(event["command"], "build");
    assert!(
        event["code"]
            .as_str()
            .is_some_and(|code| code.starts_with("polypack::E_"))
    );
    assert!(event["message"].as_str().is_some_and(|m| !m.is_empty()));
}
