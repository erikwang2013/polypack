//! T-M0-08 验收：`polypack doctor` 报告、L1 覆盖矩阵与退出码。

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const WASM: &[u8] = include_bytes!("../../polypack-plugin/tests/fixtures/reference-plugin.wasm");

/// 运行 `polypack` 二进制（cargo 测试自动注入 `CARGO_BIN_EXE_polypack`）。
fn polypack(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_polypack"))
        .args(args)
        .output()
        .expect("polypack 可执行")
}

#[test]
fn doctor_exits_zero_and_reports_l1_matrix_and_rust() {
    let out = polypack(&["doctor"]);
    assert_eq!(out.status.code(), Some(0), "doctor 默认恒 0（报告不门控）");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("L1"), "人类输出含 L1 覆盖矩阵：{stdout}");
    assert!(stdout.contains("rust"), "人类输出含 rust 探测行：{stdout}");
}

#[test]
fn doctor_json_is_json_lines() {
    let out = polypack(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(0), "doctor 默认恒 0（报告不门控）");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert!(lines.len() >= 2, "至少含报告行 + 探测器行：{stdout}");
    let values: Vec<serde_json::Value> = lines
        .iter()
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|e| panic!("行不是合法 JSON：{line}（{e}）"))
        })
        .collect();

    // 首行：doctor 报告对象，其 summary.probes 与随后的 ProbeResult 行数一致
    assert_eq!(values[0]["event"], "doctor", "报告对象 tag");
    let probes = values[0]["summary"]["probes"]
        .as_u64()
        .expect("summary.probes 为整数") as usize;
    assert_eq!(probes, values.len() - 1, "报告行数 = 每探测器一行");
    assert!(values[0]["targets"].is_array(), "报告对象含 L1 覆盖矩阵");
    let host = &values[0]["host"];
    let triple = host["triple"].as_str().expect("host.triple 为字符串");
    assert!(!triple.is_empty(), "host.triple 非空");
    assert!(host["os"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(host["arch"].as_str().is_some_and(|s| !s.is_empty()));
    for target in values[0]["targets"].as_array().expect("targets 为数组") {
        let source = target["source"].as_str().expect("target.source 为字符串");
        assert!(
            matches!(source, "builtin" | "plugin"),
            "target.source 取值合法：{target}"
        );
    }

    // 其余行：ProbeResult（带 event/host）
    for value in &values[1..] {
        assert_eq!(value["event"], "probe", "探测器行带 event:probe：{value}");
        assert_eq!(value["host"], triple, "探测器行带宿主 triple：{value}");
        assert!(value["id"].is_string(), "探测器行含 id：{value}");
        assert!(
            value["required_for"].is_array(),
            "探测器行含 required_for：{value}"
        );
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "polypack-doctor-{tag}-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("临时目录可建");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn doctor_custom_config_includes_plugin_target_and_missing_config_falls_back() {
    let dir = TempDir::new("plugin");
    std::fs::create_dir_all(dir.0.join("plugins")).expect("plugins 目录可建");
    std::fs::write(dir.0.join("plugins/reference-plugin.wasm"), WASM).expect("插件可写");
    std::fs::write(
        dir.0.join("custom.toml"),
        "schema = 1\n\n[package]\nname = \"doctor-custom\"\nversion = \"1.0.0\"\n\n\
         [ui]\nframework = \"react\"\nentry = \"index.html\"\n\n[core]\ncrate = \"core\"\n\n\
         [[plugins]]\nid = \"linux\"\npath = \"plugins/reference-plugin.wasm\"\n",
    )
    .expect("配置可写");
    let out = Command::new(env!("CARGO_BIN_EXE_polypack"))
        .args(["doctor", "--json", "--config", "custom.toml"])
        .current_dir(&dir.0)
        .output()
        .expect("polypack 可执行");
    assert_eq!(out.status.code(), Some(0), "doctor 恒 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let report: serde_json::Value =
        serde_json::from_str(stdout.lines().next().expect("首行报告")).expect("首行 JSON");
    let targets = report["targets"].as_array().expect("targets 数组");
    assert!(
        targets
            .iter()
            .any(|t| t["id"] == "linux-reference" && t["source"] == "plugin"),
        "自定义配置的插件目标应并入报告：{report}"
    );

    let out = Command::new(env!("CARGO_BIN_EXE_polypack"))
        .args(["doctor", "--json", "--config", "missing.toml"])
        .current_dir(&dir.0)
        .output()
        .expect("polypack 可执行");
    assert_eq!(out.status.code(), Some(0), "缺失配置仍恒 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let report: serde_json::Value =
        serde_json::from_str(stdout.lines().next().expect("首行报告")).expect("首行 JSON");
    let targets = report["targets"].as_array().expect("targets 数组");
    assert!(
        targets.iter().all(|t| t["source"] == "builtin"),
        "缺失配置回退内建：{report}"
    );
}
