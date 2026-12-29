//! 设置页：外观与语言、通知与更新、环境与工具路径、诊断与数据四个分组。

use std::collections::BTreeMap;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::settings::{is_dangerous_env_key, is_secret_env_key, is_valid_env_key};
use crate::ui::{Ctx, widgets};

mod appearance;
pub(crate) mod diagnostics;
mod env_tools;
mod updates;

#[cfg(test)]
mod tests;

/// 解析「每行一个目录」的 PATH 追加配置（忽略空行）。
pub fn parse_extra_path(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// 环境变量覆盖拒绝原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvReject {
    Invalid,
    Secret,
    Dangerous,
}

/// 环境变量覆盖解析错误：（行号 1 起, 键名（不含值）, 拒绝原因）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvParseError {
    pub line: usize,
    pub key: String,
    pub reason: EnvReject,
}

/// 解析「每行 KEY=VALUE」的环境变量覆盖；拒绝非法名、机密类与危险进程变量。错误只带键名。
pub fn parse_env_overrides(text: &str) -> Result<BTreeMap<String, String>, EnvParseError> {
    let mut map = BTreeMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            let key = line
                .split(|ch: char| ch.is_whitespace() || ch == '=')
                .next()
                .unwrap_or("")
                .to_string();
            return Err(EnvParseError {
                line: index + 1,
                key,
                reason: EnvReject::Invalid,
            });
        };
        let key = key.trim();
        let value = value.trim();
        let reason = if is_secret_env_key(key) {
            EnvReject::Secret
        } else if is_dangerous_env_key(key) {
            EnvReject::Dangerous
        } else if !is_valid_env_key(key) {
            EnvReject::Invalid
        } else {
            map.insert(key.to_string(), value.to_string());
            continue;
        };
        return Err(EnvParseError {
            line: index + 1,
            key: key.to_string(),
            reason,
        });
    }
    Ok(map)
}

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    appearance::add(ctx, &page);
    updates::add(ctx, &page);
    env_tools::add(ctx, &page);
    diagnostics::add(ctx, &page);
    widgets::scrolled(&page, true).upcast()
}
