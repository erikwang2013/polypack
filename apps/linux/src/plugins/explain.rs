//! 沙箱授权说明、变更摘要与写回前确认文案（纯函数，按语言返回中文/英文）。

use super::model::{Grants, PluginConfigEntry, TrustRootRef, TrustSource};

fn zh(lang: &str) -> bool {
    lang != "en"
}

/// 沙箱授权说明：默认无文件、无网络，只有列出的才允许。
pub fn explain_grants(grants: &Grants, lang: &str) -> String {
    let zh = zh(lang);
    let mut lines = Vec::new();
    lines.push(if zh {
        "默认无文件、无网络，只有下面列出的才允许。".to_string()
    } else {
        "No filesystem or network access by default; only what is listed below is allowed."
            .to_string()
    });
    if grants.fs_read.is_empty() {
        lines.push(if zh {
            "只读目录：未授权".to_string()
        } else {
            "Read-only directories: none".to_string()
        });
    } else {
        lines.push(format!(
            "{}: {}",
            if zh {
                "只读目录（相对工程根）"
            } else {
                "Read-only directories (relative to project root)"
            },
            grants.fs_read.join(", ")
        ));
    }
    if grants.fs_write.is_empty() {
        lines.push(if zh {
            "可写目录：未授权".to_string()
        } else {
            "Writable directories: none".to_string()
        });
    } else {
        lines.push(format!(
            "{}: {}",
            if zh {
                "可写目录（相对工程根）"
            } else {
                "Writable directories (relative to project root)"
            },
            grants.fs_write.join(", ")
        ));
    }
    if grants.net.is_empty() {
        lines.push(if zh {
            "允许出网域名：未授权".to_string()
        } else {
            "Allowed network hosts: none".to_string()
        });
    } else {
        let items: Vec<String> = grants.net.iter().map(|d| explain_domain(d, zh)).collect();
        lines.push(format!(
            "{}: {}",
            if zh {
                "允许出网域名（仅 http/https）"
            } else {
                "Allowed network hosts (http/https only)"
            },
            items.join(", ")
        ));
    }
    lines.push(if zh {
        "目录按工程根解析，必须存在且不能通过 `..` 或符号链接逃逸；只写域名仅匹配 http 80 / https 443 默认端口。"
            .to_string()
    } else {
        "Directories resolve under the project root, must exist, and cannot escape via `..` or symlinks; a host-only grant matches default ports http 80 / https 443 only."
            .to_string()
    });
    lines.join("\n")
}

fn explain_domain(domain: &str, zh: bool) -> String {
    if domain.contains(':') {
        if zh {
            format!("{domain}（仅该端口）")
        } else {
            format!("{domain} (that port only)")
        }
    } else if zh {
        format!("{domain}（仅默认端口 http 80 / https 443）")
    } else {
        format!("{domain} (default ports http 80 / https 443 only)")
    }
}

/// 列表卡片上的单行授权摘要。
pub fn grants_summary(grants: &Grants, lang: &str) -> String {
    if grants.is_empty() {
        return if zh(lang) {
            "无授权（沙箱默认：无文件、无网络）".to_string()
        } else {
            "No grants (sandbox default: no files, no network)".to_string()
        };
    }
    if zh(lang) {
        format!(
            "只读 {} · 可写 {} · 出网 {}",
            grants.fs_read.len(),
            grants.fs_write.len(),
            grants.net.len()
        )
    } else {
        format!(
            "read {} · write {} · net {}",
            grants.fs_read.len(),
            grants.fs_write.len(),
            grants.net.len()
        )
    }
}

/// 授权变更 diff 与确认文案（保存前展示）。
pub fn grant_confirmation(lang: &str, before: &Grants, after: &Grants) -> String {
    let zh = zh(lang);
    let mut lines = vec![if zh {
        "授权变更（写回 polypack.toml 前请确认）".to_string()
    } else {
        "Grant changes (confirm before writing polypack.toml)".to_string()
    }];
    let changes = grant_changes(before, after);
    if changes.is_empty() {
        lines.push(if zh {
            "授权没有变化。".to_string()
        } else {
            "No grant changes.".to_string()
        });
    } else {
        lines.extend(changes);
    }
    lines.push(String::new());
    lines.push(explain_grants(after, lang));
    lines.join("\n")
}

/// 授权列表逐项增减（`+/- 键: 值`），无变化返回空。
pub fn grant_changes(before: &Grants, after: &Grants) -> Vec<String> {
    let mut out = Vec::new();
    diff_list("fs_read", &before.fs_read, &after.fs_read, &mut out);
    diff_list("fs_write", &before.fs_write, &after.fs_write, &mut out);
    diff_list("net", &before.net, &after.net, &mut out);
    out
}

fn diff_list(key: &str, before: &[String], after: &[String], out: &mut Vec<String>) {
    for item in after {
        if !before.contains(item) {
            out.push(format!("+ {key}: {item}"));
        }
    }
    for item in before {
        if !after.contains(item) {
            out.push(format!("- {key}: {item}"));
        }
    }
}

fn trust_root_preview(root: &TrustRootRef) -> String {
    match &root.source {
        TrustSource::Keyring => format!(
            "[plugins.trust_root]\nname = \"{}\"\nsource = \"keyring\"",
            root.name
        ),
        TrustSource::Vault => format!(
            "[plugins.trust_root]\nname = \"{}\"\nsource = \"vault\"",
            root.name
        ),
        TrustSource::Env(var) => format!(
            "[plugins.trust_root]\nname = \"{}\"\nsource = {{ env = {{ variable = \"{var}\" }} }}",
            root.name
        ),
    }
}

/// 新增 `[[plugins]]` 条目的写回前确认：TOML 预览 + 默认沙箱说明。
pub fn add_confirmation(lang: &str, snippet: &str, grants: &Grants) -> String {
    let zh = zh(lang);
    let mut lines = vec![if zh {
        "将写入以下 [[plugins]] 条目（其余配置与注释保持不变）：".to_string()
    } else {
        "The following [[plugins]] entry will be written (all other config and comments preserved):"
            .to_string()
    }];
    lines.push(String::new());
    lines.push(snippet.to_string());
    lines.push(String::new());
    lines.push(explain_grants(grants, lang));
    lines.join("\n")
}

/// 安全字段（signature / trust_root）变更确认文案，并解释成对规则 E_PLUGIN_0008。
pub fn security_confirmation(
    lang: &str,
    sig_before: &str,
    sig_after: &str,
    root_before: &str,
    root_after: &str,
) -> String {
    let zh = zh(lang);
    let none = if zh { "未配置" } else { "not set" };
    let show = |value: &str| {
        if value.trim().is_empty() {
            none.to_string()
        } else {
            value.trim().to_string()
        }
    };
    let mut lines = vec![if zh {
        "安全字段变更（写回 polypack.toml 前请确认）".to_string()
    } else {
        "Security field changes (confirm before writing polypack.toml)".to_string()
    }];
    lines.push(format!(
        "signature: {} → {}",
        show(sig_before),
        show(sig_after)
    ));
    lines.push(format!(
        "trust_root: {} → {}",
        show(root_before),
        show(root_after)
    ));
    lines.push(if zh {
        "signature 与 trust_root 必须成对配置（否则报 E_PLUGIN_0008）；trust_root 只引用公钥（keyring / vault / env），不保存私钥。"
            .to_string()
    } else {
        "signature and trust_root must be set as a pair (otherwise E_PLUGIN_0008); trust_root references a public key only (keyring / vault / env), never a private key."
            .to_string()
    });
    lines.join("\n")
}

/// 配置条目的安全状态摘要（只读展示）。
pub fn security_summary(entry: &PluginConfigEntry, lang: &str) -> String {
    let zh = zh(lang);
    match (&entry.signature, &entry.trust_root) {
        (Some(sig), Some(root)) => {
            let source = match &root.source {
                TrustSource::Keyring => "keyring",
                TrustSource::Vault => "vault",
                TrustSource::Env(var) => var.as_str(),
            };
            if zh {
                format!(
                    "签名文件 {sig} · 信任根 {}（{}，档案 {}）",
                    format_credential_preview(root),
                    source,
                    root.name
                )
            } else {
                format!(
                    "signature {sig} · trust root {} ({source}, profile {})",
                    format_credential_preview(root),
                    root.name
                )
            }
        }
        (None, None) => {
            if zh {
                "未配置分离签名与信任根（仅可声明摘要）".to_string()
            } else {
                "No detached signature or trust root configured (digest only)".to_string()
            }
        }
        _ => {
            if zh {
                "signature / trust_root 必须成对配置（E_PLUGIN_0008）".to_string()
            } else {
                "signature / trust_root must be configured as a pair (E_PLUGIN_0008)".to_string()
            }
        }
    }
}

/// trust_root 的短展示（`keyring:name` / `vault:name` / `env:VAR`，env 额外带档案名时由调用方拼接）。
pub fn format_credential_preview(root: &TrustRootRef) -> String {
    super::model::format_credential_ref(root)
}

/// 供确认预览使用的 TOML 片段（不依赖 toml_edit）。
pub fn trust_root_snippet(root: &TrustRootRef) -> String {
    trust_root_preview(root)
}
