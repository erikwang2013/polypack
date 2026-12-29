//! 独立重签：`polypack retry --from sign` 参数构造与事件解析。

use serde_json::Value;

use crate::error_codes::parse_stderr_diagnostic;

/// 独立重签请求（`--from sign`，CLI 仅支持 Android）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetrySignRequest {
    pub config: String,
    /// 目标 id，留空按 `android`。
    pub target: String,
    pub input: Option<String>,
    pub out: Option<String>,
    pub credential: Option<String>,
    pub workspace: bool,
    pub app: Option<String>,
}

impl RetrySignRequest {
    pub fn effective_target(&self) -> String {
        let trimmed = self.target.trim();
        if trimmed.is_empty() {
            "android".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

/// 非空且去空白后的可选参数。
fn trimmed(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// 构造 `polypack retry --from sign ...` 参数（不含程序名）。
pub fn retry_sign_args(req: &RetrySignRequest) -> Vec<String> {
    let mut args = vec![
        "retry".to_string(),
        "--from".to_string(),
        "sign".to_string(),
        "--config".to_string(),
        req.config.clone(),
        "--target".to_string(),
        req.effective_target(),
    ];
    if let Some(app) = trimmed(&req.app) {
        args.push("--app".to_string());
        args.push(app.to_string());
    } else if req.workspace {
        args.push("--workspace".to_string());
    }
    for (flag, value) in [
        ("--input", trimmed(&req.input)),
        ("--out", trimmed(&req.out)),
        ("--credential", trimmed(&req.credential)),
    ] {
        if let Some(value) = value {
            args.push(flag.to_string());
            args.push(value.to_string());
        }
    }
    args
}

/// `retry-plan` 事件：重签计划摘要。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetryPlan {
    pub from: String,
    pub target: String,
    pub tool: Option<String>,
    pub input: Option<String>,
    pub output: Option<String>,
    pub key_alias: Option<String>,
    pub credential: Option<String>,
}

/// `retry-signed` 事件：重签产物与证据。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetrySigned {
    pub from: String,
    pub target: String,
    pub artifact: String,
    pub bytes: u64,
    pub digest: String,
    pub evidence: String,
    pub credential: Option<String>,
}

/// 失败信息（全局 `failed` 事件或 stderr 兜底）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetryFailure {
    pub code: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryStatus {
    Done,
    Failed,
    Cancelled,
}

/// 一次重签的终态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryOutcome {
    pub status: RetryStatus,
    pub failure: Option<RetryFailure>,
    pub stderr_tail: String,
}

/// 重签事件流状态。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetrySignState {
    pub plan: Option<RetryPlan>,
    pub signed_profile: Option<String>,
    pub signed: Option<RetrySigned>,
    pub failure: Option<RetryFailure>,
    pub warnings: Vec<String>,
    pub logs: Vec<String>,
}

fn text_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

impl RetrySignState {
    /// 折叠一条 JSONL 事件（所有原始行都记入 `logs`）。
    pub fn apply(&mut self, event: &Value) {
        self.logs.push(event.to_string());
        let name = event.get("event").and_then(Value::as_str).unwrap_or("");
        match name {
            "retry-plan" => {
                self.plan = Some(RetryPlan {
                    from: text_field(event, "from").unwrap_or_else(|| "sign".to_string()),
                    target: text_field(event, "target").unwrap_or_default(),
                    tool: text_field(event, "tool"),
                    input: text_field(event, "input"),
                    output: text_field(event, "output"),
                    key_alias: text_field(event, "key_alias"),
                    credential: text_field(event, "credential"),
                });
            }
            "signed" => {
                if let Some(target) = text_field(event, "target")
                    && let Some(signed) = &mut self.signed
                {
                    signed.target = target;
                }
                self.signed_profile = text_field(event, "profile");
            }
            "retry-signed" => {
                self.signed = Some(RetrySigned {
                    from: text_field(event, "from").unwrap_or_else(|| "sign".to_string()),
                    target: text_field(event, "target").unwrap_or_else(|| "android".to_string()),
                    artifact: text_field(event, "artifact").unwrap_or_default(),
                    bytes: event.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                    digest: text_field(event, "digest").unwrap_or_default(),
                    evidence: text_field(event, "evidence").unwrap_or_default(),
                    credential: text_field(event, "credential"),
                });
            }
            "warning" => {
                if let Some(message) = text_field(event, "message") {
                    self.warnings.push(message);
                }
            }
            "failed" => {
                let message = text_field(event, "message")
                    .or_else(|| text_field(event, "hint"))
                    .unwrap_or_default();
                self.failure = Some(RetryFailure {
                    code: text_field(event, "code"),
                    message,
                    hint: text_field(event, "hint"),
                });
            }
            _ => {}
        }
    }

    /// 收敛终态：取消优先，其次显式失败 / 非零退出 / 缺失 `retry-signed`。
    pub fn finish(
        &mut self,
        exit_ok: bool,
        exit_code: Option<i32>,
        stderr: &str,
        cancelled: bool,
    ) -> RetryOutcome {
        let stderr_tail = stderr.trim().to_string();
        if cancelled {
            return RetryOutcome {
                status: RetryStatus::Cancelled,
                failure: None,
                stderr_tail,
            };
        }
        if let Some(failure) = self.failure.clone() {
            let mut failure = failure;
            if let Some(diag) = parse_stderr_diagnostic(stderr) {
                if failure.code.is_none() {
                    failure.code = Some(diag.code);
                }
                if failure.message.is_empty() {
                    failure.message = diag.message;
                }
            }
            if failure.message.is_empty() {
                failure.message = failure.hint.clone().unwrap_or_default();
            }
            self.failure = Some(failure.clone());
            return RetryOutcome {
                status: RetryStatus::Failed,
                failure: Some(failure),
                stderr_tail,
            };
        }
        if !exit_ok {
            let mut failure = RetryFailure::default();
            if let Some(diag) = parse_stderr_diagnostic(stderr) {
                failure.code = Some(diag.code);
                failure.message = diag.message;
            }
            if failure.message.is_empty() {
                failure.message = match exit_code {
                    Some(code) => format!("retry 退出码 {code}"),
                    None => "retry 未成功结束".to_string(),
                };
            }
            self.failure = Some(failure.clone());
            return RetryOutcome {
                status: RetryStatus::Failed,
                failure: Some(failure),
                stderr_tail,
            };
        }
        if self.signed.is_none() {
            let failure = RetryFailure {
                code: None,
                message: "retry 未返回 retry-signed 事件".to_string(),
                hint: None,
            };
            self.failure = Some(failure.clone());
            return RetryOutcome {
                status: RetryStatus::Failed,
                failure: Some(failure),
                stderr_tail,
            };
        }
        RetryOutcome {
            status: RetryStatus::Done,
            failure: None,
            stderr_tail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn args_default_target_and_include_overrides() {
        let request = RetrySignRequest {
            config: "/w/polypack.toml".into(),
            target: " ".into(),
            input: Some(" /tmp/app.apk ".into()),
            out: None,
            credential: Some("env:KEY".into()),
            workspace: false,
            app: None,
        };
        assert_eq!(
            retry_sign_args(&request),
            vec![
                "retry",
                "--from",
                "sign",
                "--config",
                "/w/polypack.toml",
                "--target",
                "android",
                "--input",
                "/tmp/app.apk",
                "--credential",
                "env:KEY"
            ]
        );
        let member = RetrySignRequest {
            config: "/w/polypack.toml".into(),
            target: "android".into(),
            app: Some("mobile".into()),
            out: Some("signed.apk".into()),
            workspace: true,
            ..Default::default()
        };
        let args = retry_sign_args(&member);
        assert!(args.contains(&"--app".to_string()));
        assert!(!args.contains(&"--workspace".to_string()));
        assert_eq!(args.last().map(String::as_str), Some("signed.apk"));
        assert!(
            retry_sign_args(&RetrySignRequest {
                workspace: true,
                ..Default::default()
            })
            .contains(&"--workspace".to_string())
        );
    }

    #[test]
    fn parses_plan_signed_retry_signed_events() {
        let mut state = RetrySignState::default();
        state.apply(&json!({
            "event": "retry-plan", "from": "sign", "target": "android", "rerun": true,
            "tool": "apksigner", "input": "in.apk", "output": "out.apk",
            "key_alias": "release", "credential": "env:KEY"
        }));
        state.apply(&json!({"event": "signed", "profile": "release", "target": "android"}));
        state.apply(&json!({
            "event": "retry-signed", "from": "sign", "target": "android", "rerun": true,
            "credential": "env:KEY", "artifact": "out.apk", "bytes": 1234,
            "digest": "sha256:abc", "evidence": "apksigner verified"
        }));
        let plan = state.plan.as_ref().unwrap();
        assert_eq!(plan.tool.as_deref(), Some("apksigner"));
        assert_eq!(plan.input.as_deref(), Some("in.apk"));
        assert_eq!(state.signed_profile.as_deref(), Some("release"));
        let signed = state.signed.as_ref().unwrap();
        assert_eq!(signed.artifact, "out.apk");
        assert_eq!(signed.bytes, 1234);
        assert_eq!(signed.digest, "sha256:abc");
        assert_eq!(signed.evidence, "apksigner verified");
        assert_eq!(signed.target, "android");
        let outcome = state.finish(true, Some(0), "", false);
        assert_eq!(outcome.status, RetryStatus::Done);
        assert!(outcome.failure.is_none());
    }

    #[test]
    fn handles_global_failed_event_and_missing_artifact() {
        let mut state = RetrySignState::default();
        state.apply(&json!({
            "event": "failed", "command": "retry", "code": "E_RETRY_0001",
            "message": "缺少 APK 输入", "hint": "传 --input"
        }));
        let outcome = state.finish(false, Some(1), "", false);
        assert_eq!(outcome.status, RetryStatus::Failed);
        let failure = outcome.failure.unwrap();
        assert_eq!(failure.code.as_deref(), Some("E_RETRY_0001"));
        assert_eq!(failure.message, "缺少 APK 输入");
        assert_eq!(failure.hint.as_deref(), Some("传 --input"));

        let mut empty = RetrySignState::default();
        let outcome = empty.finish(true, Some(0), "", false);
        assert_eq!(outcome.status, RetryStatus::Failed);
        let cancelled = empty.finish(false, Some(130), "", true);
        assert_eq!(cancelled.status, RetryStatus::Cancelled);
    }
}
