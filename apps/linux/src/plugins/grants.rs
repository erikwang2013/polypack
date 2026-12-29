//! 插件 id / 路径 / 授权清单校验（镜像 CLI 规则）。
//!
//! 规则镜像 CLI：`plugin new` 用 kebab-case id，索引安装用反向域名 id；
//! 授权目录相对工程根且不得越界；出网域名为小写 `host` 或 `host:port`。

use std::path::Path;

use super::model::Grants;

/// `plugin new` 的 id 规则（kebab-case，≤64，首尾非 `-`，不含 `--`）。
pub fn valid_new_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && !id.ends_with('-')
        && !id.contains("--")
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// 索引 / 反向域名 id 规则（至少两段，每段 ≤63，小写字母/数字/`-`，总长 ≤128）。
pub fn valid_index_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.split('.').count() >= 2
        && id.split('.').all(|segment| {
            !segment.is_empty()
                && segment.len() <= 63
                && !segment.starts_with('-')
                && !segment.ends_with('-')
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

/// 配置条目 id：接受 kebab-case（本地新建）或反向域名（索引安装）两种合法形式。
pub fn valid_config_plugin_id(id: &str) -> bool {
    valid_new_plugin_id(id) || valid_index_plugin_id(id)
}

/// 解析并校验 `id[@version]` 安装规格；版本非空且不含空白 / 非法字符。
pub fn parse_plugin_spec(spec: &str) -> Result<(String, Option<String>), String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("请填写插件 id 或 id@version".to_string());
    }
    let (id, version) = match trimmed.rsplit_once('@') {
        Some((id, version)) => {
            if version.is_empty() {
                return Err(format!("插件版本为空：{trimmed:?}"));
            }
            if version.len() > 64
                || !version
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
            {
                return Err(format!("插件版本格式非法：{version:?}"));
            }
            (id, Some(version.to_string()))
        }
        None => (trimmed, None),
    };
    if !valid_index_plugin_id(id) {
        return Err(format!(
            "插件 id 非法：{id:?}（需反向域名式小写 id，如 dev.polypack.example）"
        ));
    }
    Ok((id.to_string(), version))
}

/// 制品摘要格式：`blake3-<64 位十六进制>`（大小写 hex 均可，与宿主同口径）。
pub fn validate_sri(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    let valid = trimmed
        .strip_prefix("blake3-")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if valid {
        Ok(trimmed.to_string())
    } else {
        Err(format!(
            "摘要格式非法：需 blake3-<64 位十六进制>（可用「摘要」工具生成）：{trimmed}"
        ))
    }
}

/// 本地路径输入：拒绝空值、`scheme://` 与 `env:`/`file:` 等协议前缀，只接受本地文件/目录。
pub fn validate_local_path(input: &str, label: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(format!("请填写{label}"));
    }
    if value.contains("://") {
        return Err(format!(
            "{label}只接受本地路径，不接受 URL：{value}（索引与制品需先下载到本地）"
        ));
    }
    if let Some(colon) = value.find(':') {
        let prefix = &value[..colon];
        let scheme_like = !prefix.is_empty()
            && !prefix.contains('/')
            && prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        if scheme_like {
            return Err(format!(
                "{label}只接受本地路径，不接受协议前缀 {prefix}:（例如 http: / file:）"
            ));
        }
    }
    Ok(value.to_string())
}

/// 配置内相对路径（`path` / `signature` / 授权目录）：相对工程根、不得越界。
pub fn validate_relative_config_path(input: &str, label: &str) -> Result<String, String> {
    let value = validate_local_path(input, label)?;
    if value.starts_with('/') {
        return Err(format!("{label}必须是相对工程根的路径：{value}"));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in value.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("{label}越出工程根：{value}"));
                }
            }
            normal => parts.push(normal),
        }
    }
    if parts.is_empty() {
        return Err(format!("{label}不能为空路径"));
    }
    Ok(parts.join("/"))
}

/// 出网域名规范化（`host` / `host:port`，小写、去尾点；与 capability 同规则）。
pub fn validate_net_domain(input: &str) -> Result<String, String> {
    let raw = input.trim().trim_end_matches('.').to_ascii_lowercase();
    if raw.is_empty() {
        return Err("出网域名不能为空".to_string());
    }
    let (host, port) = match raw.rsplit_once(':') {
        Some((host, port)) => {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("授权域名端口非法：{raw}"));
            }
            (host, Some(port))
        }
        None => (raw.as_str(), None),
    };
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'));
    if !host_ok || host.starts_with('.') || host.ends_with('.') {
        return Err(format!("授权域名非法：{raw}（只写主机名或 主机:端口）"));
    }
    let Some(port) = port else {
        return Ok(host.to_string());
    };
    let port = port
        .parse::<u16>()
        .map_err(|_| format!("授权域名端口非法：{raw}"))?;
    if port == 0 {
        return Err(format!("授权域名端口非法：{raw}"));
    }
    Ok(format!("{host}:{port}"))
}

/// 规范化并去重授权清单（保持输入顺序）。
pub fn validate_grants(input: &Grants) -> Result<Grants, String> {
    let fs_read = normalize_dirs(&input.fs_read, "只读目录")?;
    let fs_write = normalize_dirs(&input.fs_write, "可写目录")?;
    let mut net = Vec::new();
    for domain in &input.net {
        let domain = validate_net_domain(domain)?;
        if !net.contains(&domain) {
            net.push(domain);
        }
    }
    Ok(Grants {
        fs_read,
        fs_write,
        net,
    })
}

fn normalize_dirs(dirs: &[String], label: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for dir in dirs {
        if dir.trim().is_empty() {
            continue;
        }
        let dir = validate_relative_config_path(dir, label)?;
        if !out.contains(&dir) {
            out.push(dir);
        }
    }
    Ok(out)
}

/// 工程根下不存在的授权目录（UI 提示用；不阻断保存）。
pub fn missing_grant_dirs(root: &Path, grants: &Grants) -> Vec<String> {
    grants
        .fs_read
        .iter()
        .chain(grants.fs_write.iter())
        .filter(|dir| !root.join(dir).is_dir())
        .cloned()
        .collect()
}
