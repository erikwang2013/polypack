//! Vault 连接探测（零额外依赖：std TCP + http 明文健康检查）与 KV v2 路径提示。

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

/// Vault 地址 / CA 证书的环境变量名（非机密，经设置页 env_overrides 注入 sidecar）。
pub const ENV_VAULT_ADDR: &str = "VAULT_ADDR";
pub const ENV_VAULT_CACERT: &str = "VAULT_CACERT";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultProbeOk {
    /// http 健康检查返回的 HTTP 状态码（任何状态码都说明服务可达）。
    Http(u16),
    /// https 端口 TCP 可达（未做 TLS 证书校验）。
    Https,
}

impl VaultProbeOk {
    pub fn text(&self, lang: &str) -> String {
        match self {
            Self::Http(code) => {
                if lang == "zh" {
                    format!("连接成功（HTTP {code}）")
                } else {
                    format!("Connected (HTTP {code})")
                }
            }
            Self::Https => {
                if lang == "zh" {
                    "HTTPS 端口可达（未做 TLS 证书校验）".to_string()
                } else {
                    "HTTPS reachable (TLS certificate not verified)".to_string()
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultProbeError {
    InvalidAddr,
    MissingCacert(String),
    Connect(String),
    Protocol(String),
}

impl VaultProbeError {
    pub fn text(&self, lang: &str) -> String {
        let zh = lang == "zh";
        match self {
            Self::InvalidAddr => {
                if zh {
                    "Vault 地址必须是 http:// 或 https:// URL（可带端口与路径前缀）".to_string()
                } else {
                    "Vault address must be an http:// or https:// URL".to_string()
                }
            }
            Self::MissingCacert(path) => {
                if zh {
                    format!("VAULT_CACERT 文件不存在：{path}")
                } else {
                    format!("VAULT_CACERT file does not exist: {path}")
                }
            }
            Self::Connect(reason) => {
                if zh {
                    format!("无法连接 Vault：{reason}")
                } else {
                    format!("Cannot connect to Vault: {reason}")
                }
            }
            Self::Protocol(reason) => {
                if zh {
                    format!("Vault 响应不是合法 HTTP：{reason}")
                } else {
                    format!("Vault response is not valid HTTP: {reason}")
                }
            }
        }
    }
}

/// KV v2 中该档案的路径（`secret/data/<档案名>`）。
pub fn vault_path(profile: &str) -> String {
    format!("secret/data/{profile}")
}

struct ParsedAddr {
    https: bool,
    host: String,
    port: u16,
    prefix: String,
}

fn parse_addr(addr: &str) -> Result<ParsedAddr, VaultProbeError> {
    let trimmed = addr.trim();
    let (https, rest) = if let Some(rest) = trimmed.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(VaultProbeError::InvalidAddr);
    };
    if rest.is_empty()
        || rest
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '@' | '?' | '#'))
    {
        return Err(VaultProbeError::InvalidAddr);
    }
    let (authority, prefix) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{}", path.trim_end_matches('/'))),
        None => (rest, String::new()),
    };
    if authority.is_empty() {
        return Err(VaultProbeError::InvalidAddr);
    }
    let default_port = if https { 443 } else { 80 };
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let (host, tail) = stripped
            .split_once(']')
            .ok_or(VaultProbeError::InvalidAddr)?;
        let port = match tail.strip_prefix(':') {
            Some(raw) => raw
                .parse::<u16>()
                .map_err(|_| VaultProbeError::InvalidAddr)?,
            None if tail.is_empty() => default_port,
            None => return Err(VaultProbeError::InvalidAddr),
        };
        (host.to_string(), port)
    } else if let Some((host, raw_port)) = authority.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return Err(VaultProbeError::InvalidAddr);
        }
        let port = raw_port
            .parse::<u16>()
            .map_err(|_| VaultProbeError::InvalidAddr)?;
        (host.to_string(), port)
    } else {
        (authority.to_string(), default_port)
    };
    if host.is_empty() || host.len() > 255 {
        return Err(VaultProbeError::InvalidAddr);
    }
    Ok(ParsedAddr {
        https,
        host,
        port,
        prefix,
    })
}

/// 探测 Vault 可达性：校验地址、https 时校验 cacert 文件、TCP 连接并做 http 健康检查。
pub fn probe_vault(
    addr: &str,
    cacert: Option<&Path>,
    timeout: Duration,
) -> Result<VaultProbeOk, VaultProbeError> {
    let parsed = parse_addr(addr)?;
    if parsed.https
        && let Some(path) = cacert
        && !path.as_os_str().is_empty()
        && !path.is_file()
    {
        return Err(VaultProbeError::MissingCacert(path.display().to_string()));
    }
    let sockets: Vec<_> = (parsed.host.as_str(), parsed.port)
        .to_socket_addrs()
        .map_err(|err| VaultProbeError::Connect(err.to_string()))?
        .collect();
    if sockets.is_empty() {
        return Err(VaultProbeError::Connect("地址无法解析".to_string()));
    }
    let mut last_error = String::new();
    let mut stream = None;
    for socket in sockets {
        match TcpStream::connect_timeout(&socket, timeout) {
            Ok(connected) => {
                stream = Some(connected);
                break;
            }
            Err(err) => last_error = err.to_string(),
        }
    }
    let mut stream = stream.ok_or(VaultProbeError::Connect(last_error))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    if parsed.https {
        return Ok(VaultProbeOk::Https);
    }
    let request = format!(
        "GET {}/v1/sys/health HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        parsed.prefix, parsed.host
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|err| VaultProbeError::Connect(err.to_string()))?;
    let mut buffer = [0u8; 512];
    let read = stream
        .read(&mut buffer)
        .map_err(|err| VaultProbeError::Protocol(err.to_string()))?;
    let head = String::from_utf8_lossy(&buffer[..read]);
    let status_line = head.lines().next().unwrap_or("");
    let code = status_line
        .strip_prefix("HTTP/")
        .and_then(|rest| rest.split_whitespace().nth(1))
        .and_then(|raw| raw.parse::<u16>().ok())
        .ok_or_else(|| VaultProbeError::Protocol("缺少 HTTP 状态行".to_string()))?;
    Ok(VaultProbeOk::Http(code))
}
