//! 开发预览：host/port 校验、`dev` 参数构建与 JSON 事件解析。

use std::path::Path;

use serde_json::Value;

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 5173;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevConfig {
    pub host: String,
    pub port: u16,
}

/// 校验监听地址与端口。CLI 以 `http://{host}:{port}` 拼接 URL，故拒绝冒号（不支持 IPv6 方括号）。
pub fn validate_dev_config(host: &str, port: &str) -> Result<DevConfig, String> {
    let host = host.trim();
    if host.is_empty() {
        return Err("监听地址不能为空".to_string());
    }
    if host.chars().any(|ch| {
        ch.is_whitespace()
            || ch.is_control()
            || matches!(
                ch,
                ':' | '/' | '\\' | '[' | ']' | '?' | '#' | '@' | '"' | '\''
            )
    }) {
        return Err(format!(
            "监听地址非法：{host}（示例：127.0.0.1；不支持 IPv6 方括号）"
        ));
    }
    let raw = port.trim();
    if raw.is_empty() || !raw.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(format!("端口需为 1–65535 的数字：{raw}"));
    }
    let port: u16 = raw
        .parse()
        .map_err(|_| format!("端口需为 1–65535 的数字：{raw}"))?;
    if port == 0 {
        return Err("端口需在 1–65535 之间".to_string());
    }
    Ok(DevConfig {
        host: host.to_string(),
        port,
    })
}

pub fn build_dev_args(config_path: &Path, config: &DevConfig) -> Result<Vec<String>, String> {
    if config_path.as_os_str().is_empty() {
        return Err("缺少工程配置路径（请先打开工程）".to_string());
    }
    Ok(vec![
        "dev".to_string(),
        "--config".to_string(),
        config_path.display().to_string(),
        "--host".to_string(),
        config.host.clone(),
        "--port".to_string(),
        config.port.to_string(),
    ])
}

/// 长驻 `dev --json` 事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevEvent {
    Started {
        url: String,
        ui: String,
        core: String,
    },
    Rebuilt {
        build: u64,
        ui: bool,
        core: bool,
    },
}

pub fn parse_dev_event(value: &Value) -> Option<DevEvent> {
    match value.get("event")?.as_str()? {
        "dev_started" => Some(DevEvent::Started {
            url: value.get("url")?.as_str()?.to_string(),
            ui: value
                .get("ui")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            core: value
                .get("core")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        }),
        "dev_rebuilt" => Some(DevEvent::Rebuilt {
            build: value.get("build")?.as_u64()?,
            ui: value.get("ui").and_then(Value::as_bool).unwrap_or(false),
            core: value.get("core").and_then(Value::as_bool).unwrap_or(false),
        }),
        _ => None,
    }
}

pub fn is_launchable_url(url: &str) -> bool {
    let url = url.trim();
    (url.starts_with("http://") || url.starts_with("https://"))
        && url.len() > "https://".len()
        && !url.chars().any(|ch| ch.is_whitespace() || ch.is_control())
}
