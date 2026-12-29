//! `polypack doctor --json` 解析：体检摘要、探测器、目标缺口。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sidecar::Sidecar;

/// 已找到的探测器信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeFound {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub version: String,
}

/// 单个探测器的检查结果行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeItem {
    pub id: String,
    #[serde(default)]
    pub found: Option<ProbeFound>,
    #[serde(default)]
    pub required_for: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// 目标就绪缺口（doctor 摘要行的 `targets[]`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetGap {
    pub id: String,
    #[serde(default)]
    pub missing: Vec<String>,
    #[serde(default)]
    pub ready: bool,
    /// 目标来源：`builtin` 或 `plugin`（旧版无此字段）。
    #[serde(default)]
    pub source: Option<String>,
}

/// doctor 摘要计数。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorSummary {
    #[serde(default)]
    pub found: usize,
    #[serde(default)]
    pub missing: usize,
    #[serde(default)]
    pub probes: usize,
    #[serde(default)]
    pub targets_ready: usize,
}

#[derive(Deserialize)]
struct RawDoctor {
    #[serde(default)]
    summary: DoctorSummary,
    #[serde(default)]
    targets: Vec<TargetGap>,
}

/// 一次体检的完整结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoctorReport {
    pub summary: DoctorSummary,
    pub probes: Vec<ProbeItem>,
    pub targets: Vec<TargetGap>,
}

impl DoctorReport {
    /// 从 `doctor --json` 事件流解析：`event:"doctor"` 摘要行 + 探测器行（`event:"probe"`，兼容旧的无 `event` 行）。
    pub fn from_events(events: &[Value]) -> Option<Self> {
        let mut report = Self::default();
        let mut saw_doctor = false;
        for event in events {
            let event_name = event.get("event").and_then(Value::as_str);
            if event_name == Some("doctor") {
                if let Ok(raw) = serde_json::from_value::<RawDoctor>(event.clone()) {
                    report.summary = raw.summary;
                    report.targets = raw.targets;
                    saw_doctor = true;
                }
            } else if matches!(event_name, None | Some("probe"))
                && event.get("id").and_then(Value::as_str).is_some()
                && let Ok(probe) = serde_json::from_value::<ProbeItem>(event.clone())
            {
                report.probes.push(probe);
            }
        }
        if saw_doctor || !report.probes.is_empty() {
            Some(report)
        } else {
            None
        }
    }

    /// 从 stdout 原文解析（忽略非 JSON 行）。
    pub fn parse_stdout(stdout: &str) -> Option<Self> {
        let events: Vec<Value> = stdout
            .lines()
            .filter_map(|line| serde_json::from_str(line.trim()).ok())
            .collect();
        Self::from_events(&events)
    }

    /// 运行 `polypack doctor --json`（无工作目录）。
    pub fn run(
        sidecar: &Sidecar,
        extra_env: &BTreeMap<String, String>,
        extra_path: &[String],
    ) -> Result<Self, String> {
        Self::run_in(sidecar, None, None, extra_env, extra_path)
    }

    /// 在指定工作目录运行（工程根目录可让 doctor 纳入插件目标）。
    pub fn run_in(
        sidecar: &Sidecar,
        cwd: Option<&Path>,
        config: Option<&Path>,
        extra_env: &BTreeMap<String, String>,
        extra_path: &[String],
    ) -> Result<Self, String> {
        let args = doctor_args(config);
        let output = sidecar.run_json(&args, cwd, extra_env, extra_path)?;
        if let Some(report) = Self::from_events(&output.events) {
            return Ok(report);
        }
        let tail = output.stderr.trim();
        Err(if tail.is_empty() {
            format!("doctor 未返回可解析结果（退出码 {:?}）", output.code)
        } else {
            format!("doctor 失败：{tail}")
        })
    }

    /// 缺失探测器数量。
    pub fn missing_count(&self) -> usize {
        self.probes
            .iter()
            .filter(|probe| probe.found.is_none())
            .count()
    }
}

fn doctor_args(config: Option<&Path>) -> Vec<String> {
    let mut args = vec!["doctor".to_string()];
    if let Some(config) = config {
        args.push("--config".to_string());
        args.push(config.to_string_lossy().into_owned());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = concat!(
        r#"{"event":"doctor","host":{"triple":"x86_64-unknown-linux-gnu","os":"linux","arch":"x86_64"},"summary":{"found":4,"missing":2,"probes":6,"targets_ready":40},"targets":[{"id":"linux","missing":[],"ready":true,"source":"builtin"},{"id":"android","missing":["android-sdk"],"ready":false,"source":"builtin"}]}"#,
        "\n",
        r#"{"event":"probe","host":"x86_64-unknown-linux-gnu","id":"rust","found":{"id":"rust","path":"/home/u/.rustup/toolchains/stable","version":"rustc 1.99.0"},"required_for":["android","linux","web"],"note":null}"#,
        "\n",
        r#"{"id":"android-sdk","found":null,"required_for":["android"],"note":"请安装 Android SDK"}"#,
        "\n",
        "not json\n",
    );

    #[test]
    fn parses_real_shaped_doctor_stream() {
        let report = DoctorReport::parse_stdout(SAMPLE).expect("可解析");
        assert_eq!(report.summary.found, 4);
        assert_eq!(report.summary.missing, 2);
        assert_eq!(report.summary.probes, 6);
        assert_eq!(report.summary.targets_ready, 40);
        assert_eq!(report.targets.len(), 2);
        assert!(report.targets[0].ready);
        assert_eq!(report.targets[1].missing, vec!["android-sdk".to_string()]);
        assert_eq!(report.probes.len(), 2);
        let rust = report
            .probes
            .iter()
            .find(|probe| probe.id == "rust")
            .unwrap();
        assert_eq!(
            rust.found.as_ref().map(|found| found.path.as_str()),
            Some("/home/u/.rustup/toolchains/stable")
        );
        assert_eq!(
            rust.found.as_ref().map(|found| found.version.as_str()),
            Some("rustc 1.99.0")
        );
        assert_eq!(rust.required_for.len(), 3);
        let sdk = report
            .probes
            .iter()
            .find(|probe| probe.id == "android-sdk")
            .unwrap();
        assert!(sdk.found.is_none());
        assert_eq!(sdk.note.as_deref(), Some("请安装 Android SDK"));
        assert_eq!(report.missing_count(), 1);
    }

    #[test]
    fn empty_or_garbage_returns_none() {
        assert!(DoctorReport::parse_stdout("").is_none());
        assert!(DoctorReport::parse_stdout("garbage\n{}").is_none());
    }

    #[test]
    fn passes_custom_config_path_to_doctor() {
        assert_eq!(doctor_args(None), vec!["doctor"]);
        assert_eq!(
            doctor_args(Some(Path::new("/tmp/demo/custom.toml"))),
            vec!["doctor", "--config", "/tmp/demo/custom.toml"]
        );
    }

    #[test]
    fn live_doctor_if_sidecar_present() {
        let Ok(sidecar) = Sidecar::locate() else {
            return;
        };
        let report = DoctorReport::run(&sidecar, &BTreeMap::new(), &[]).expect("doctor 可运行");
        assert!(report.summary.probes >= 1);
        assert!(!report.probes.is_empty());
        assert!(report.probes.iter().any(|probe| probe.id == "rust"));
        assert!(!report.targets.is_empty());
        assert!(report.summary.targets_ready <= report.targets.len());
    }
}
