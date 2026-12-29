//! 应用设置：`${XDG_CONFIG_HOME:-$HOME/.config}/polypack-app/settings.json`。
//!
//! 只存非机密项（语言、外观、最近项目、PATH 补全、环境覆盖）；绝不存凭据。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

mod tool_env;
mod update_info;

pub use tool_env::{
    EnvValueError, TOOL_ENV_KEYS, ToolEnvKey, ValueKind, effective_path_dirs,
    effective_path_string, expand_tilde, format_path_sources, is_known_tool_key, is_tool_path_key,
    tool_env_meta, validate_tool_value,
};
pub use update_info::{
    DOCS_LINKS, DocLink, InstallForm, OTA_DISTINCTION_EN, OTA_DISTINCTION_ZH, RELEASES_URL,
    REPO_URL, UpdateGuidance, detect_install_form, update_guidance,
};

/// 最近项目上限。
pub const RECENT_LIMIT: usize = 10;
/// 已导入钥匙串的凭据档案名上限。
pub const CREDENTIAL_PROFILES_LIMIT: usize = 64;
/// 默认与允许的窗口尺寸范围。
pub const DEFAULT_WINDOW_WIDTH: i32 = 1180;
pub const DEFAULT_WINDOW_HEIGHT: i32 = 760;
pub const MIN_WINDOW_WIDTH: i32 = 640;
pub const MIN_WINDOW_HEIGHT: i32 = 480;
pub const MAX_WINDOW_DIM: i32 = 10_000;

/// 上次开始但尚未正常结束的长任务信息（仅用于启动提示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastTask {
    pub label: String,
    #[serde(default)]
    pub started_unix: u64,
}

/// 最近项目条目：目录或任意文件名的配置文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: String,
    #[serde(default)]
    pub config: bool,
}

fn deserialize_recent<'de, D>(deserializer: D) -> Result<Vec<RecentProject>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Item {
        Path(String),
        Entry {
            path: String,
            #[serde(default)]
            config: bool,
        },
    }
    let items = Vec::<Item>::deserialize(deserializer)?;
    Ok(items
        .into_iter()
        .map(|item| match item {
            Item::Path(path) => RecentProject {
                path,
                config: false,
            },
            Item::Entry { path, config } => RecentProject { path, config },
        })
        .collect())
}

/// 持久化设置（缺字段按默认值补齐；未知字段忽略）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 界面语言模式：`system` / `zh` / `en`。
    pub lang: String,
    /// 外观：`system` / `light` / `dark`。
    pub theme: String,
    /// 最近打开的项目（最新在前）；兼容旧版纯字符串数组。
    #[serde(deserialize_with = "deserialize_recent")]
    pub recent_projects: Vec<RecentProject>,
    /// 追加到 sidecar PATH 前的目录列表。
    pub extra_path: Vec<String>,
    /// 仅注入 sidecar 子进程的环境变量覆盖。
    pub env_overrides: BTreeMap<String, String>,
    /// 首次引导是否完成。
    pub onboarding_done: bool,
    /// 由本应用写入系统钥匙串的凭据档案名（不含机密值）。
    pub credential_profiles: Vec<String>,
    /// 构建页模式：`simple` 或 `advanced`。
    pub mode: String,
    /// 构建完成 / 失败时是否发送系统通知。
    pub notifications: bool,
    /// 默认构建 profile：`local` 或 `ci`。
    pub default_profile: String,
    /// 启动行为：`home` 显示首页，`restore` 恢复上次项目。
    pub startup: String,
    /// 应用更新渠道：`stable` 或 `beta`。
    pub update_channel: String,
    /// 最近一次成功打开的工程（用于启动恢复）。
    pub last_project: Option<RecentProject>,
    /// 上次退出时尚未完成的长任务；正常完成后清除。
    pub last_task: Option<LastTask>,
    /// 上次关窗时的窗口尺寸（像素）与最大化状态。
    pub window_width: i32,
    pub window_height: i32,
    pub window_maximized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: detect_system_lang(),
            theme: "system".to_string(),
            recent_projects: Vec::new(),
            extra_path: Vec::new(),
            env_overrides: BTreeMap::new(),
            onboarding_done: false,
            credential_profiles: Vec::new(),
            mode: "simple".to_string(),
            notifications: true,
            default_profile: "local".to_string(),
            startup: "home".to_string(),
            update_channel: "stable".to_string(),
            last_project: None,
            last_task: None,
            window_width: DEFAULT_WINDOW_WIDTH,
            window_height: DEFAULT_WINDOW_HEIGHT,
            window_maximized: false,
        }
    }
}

/// 机密类环境变量名片段（大小写不敏感匹配）；覆盖 `POLYPACK_*_CRED`、`AWS_*` 等。
const SECRET_KEY_PARTS: [&str; 15] = [
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "PASS",
    "PRIVATE_KEY",
    "CREDENTIAL",
    "CRED",
    "API_KEY",
    "ACCESS_KEY",
    "AUTH",
    "COOKIE",
    "SESSION",
    "BEARER",
    "SIGNATURE",
];

/// 危险进程变量（覆盖前需要拒绝）：PATH/HOME/动态链接器/Shell 启动钩子等。
const DANGEROUS_ENV_KEYS: &[&str] = &[
    "PATH",
    "HOME",
    "SHELL",
    "IFS",
    "ENV",
    "BASH_ENV",
    "CDPATH",
    "GLOBIGNORE",
    "PROMPT_COMMAND",
    "USER",
    "LOGNAME",
    "TMPDIR",
    "TMP",
    "TEMP",
    "PWD",
    "OLDPWD",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_RUNTIME_DIR",
    "GCONV_PATH",
    "LOCPATH",
    "NLSPATH",
    "HOSTALIASES",
];

/// 环境变量名是否匹配 `^[A-Z_][A-Z0-9_]*$`。
pub fn is_valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first != '_' && !first.is_ascii_uppercase() {
        return false;
    }
    chars.all(|ch| ch == '_' || ch.is_ascii_uppercase() || ch.is_ascii_digit())
}

/// 环境变量名是否像机密（大小写不敏感）；已知工具键除外。
pub fn is_secret_env_key(key: &str) -> bool {
    if tool_env::is_known_tool_key(key.trim()) {
        return false;
    }
    let upper = key.to_ascii_uppercase();
    SECRET_KEY_PARTS.iter().any(|part| upper.contains(part))
}

/// 是否危险进程变量（PATH/HOME/LD_*/DYLD_*/BASH_FUNC_* 等）。
pub fn is_dangerous_env_key(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    DANGEROUS_ENV_KEYS.contains(&upper.as_str())
        || upper.starts_with("LD_")
        || upper.starts_with("DYLD_")
        || upper.starts_with("BASH_FUNC_")
}

/// 允许写入设置 / 注入 sidecar 的环境变量名：合法大写名、非机密、非危险进程变量。
pub fn is_allowed_env_key(key: &str) -> bool {
    is_valid_env_key(key) && !is_secret_env_key(key) && !is_dangerous_env_key(key)
}

/// 从 locale 环境值解析语言：首个非空值以 `zh` 开头 → `zh`，否则 `en`。
pub fn detect_lang_from_env(
    lc_all: Option<&str>,
    lc_messages: Option<&str>,
    lang: Option<&str>,
) -> &'static str {
    for value in [lc_all, lc_messages, lang] {
        if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
            return if value.to_ascii_lowercase().starts_with("zh") {
                "zh"
            } else {
                "en"
            };
        }
    }
    "en"
}

fn detect_system_lang() -> String {
    let lc_all = std::env::var("LC_ALL").ok();
    let lc_messages = std::env::var("LC_MESSAGES").ok();
    let lang = std::env::var("LANG").ok();
    detect_lang_from_env(lc_all.as_deref(), lc_messages.as_deref(), lang.as_deref()).to_string()
}

/// 语言模式 → 实际语言：`system` 跟随系统 locale，`zh` / `en` 固定，其余按 `en`。
pub fn effective_lang(mode: &str) -> &'static str {
    match mode {
        "zh" => "zh",
        "en" => "en",
        "system" => {
            let lc_all = std::env::var("LC_ALL").ok();
            let lc_messages = std::env::var("LC_MESSAGES").ok();
            let lang = std::env::var("LANG").ok();
            detect_lang_from_env(lc_all.as_deref(), lc_messages.as_deref(), lang.as_deref())
        }
        _ => "en",
    }
}

/// 默认设置文件路径（`XDG_CONFIG_HOME` 优先）。
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("polypack-app").join("settings.json")
}

/// 从显式路径加载设置；文件缺失或损坏时返回默认值。
pub fn load(path: &Path) -> Settings {
    let parsed = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok());
    let mut settings = parsed.unwrap_or_default();
    settings.normalize();
    settings
}

/// 启动时自动恢复的工程：仅 `startup=restore` 且存在上次打开的工程时返回。
pub fn startup_selection(settings: &Settings) -> Option<RecentProject> {
    if settings.startup != "restore" {
        return None;
    }
    settings
        .last_project
        .clone()
        .filter(|entry| !entry.path.trim().is_empty())
}

impl Settings {
    /// 约束字段取值并丢弃机密 / 非法环境变量覆盖（加载与保存前都调用）。
    pub fn normalize(&mut self) {
        if !matches!(self.lang.as_str(), "system" | "zh" | "en") {
            self.lang = "en".to_string();
        }
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = "system".to_string();
        }
        if !matches!(self.mode.as_str(), "simple" | "advanced") {
            self.mode = "simple".to_string();
        }
        if !matches!(self.default_profile.as_str(), "local" | "ci") {
            self.default_profile = "local".to_string();
        }
        if !matches!(self.startup.as_str(), "home" | "restore") {
            self.startup = "home".to_string();
        }
        if !matches!(self.update_channel.as_str(), "stable" | "beta") {
            self.update_channel = "stable".to_string();
        }
        if self
            .last_project
            .as_ref()
            .is_some_and(|entry| entry.path.trim().is_empty())
        {
            self.last_project = None;
        } else if let Some(entry) = &mut self.last_project {
            entry.path = entry.path.trim().to_string();
        }
        self.window_width = self.window_width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_DIM);
        self.window_height = self.window_height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_DIM);
        if self
            .last_task
            .as_ref()
            .is_some_and(|task| task.label.trim().is_empty())
        {
            self.last_task = None;
        } else if let Some(task) = &mut self.last_task {
            task.label = task.label.trim().to_string();
        }
        self.recent_projects
            .retain(|item| !item.path.trim().is_empty());
        self.recent_projects.truncate(RECENT_LIMIT);
        self.extra_path.retain(|dir| !dir.trim().is_empty());
        self.env_overrides.retain(|key, _| is_allowed_env_key(key));
        let mut seen = std::collections::BTreeSet::new();
        self.credential_profiles.retain_mut(|name| {
            let trimmed = name.trim().to_string();
            *name = trimmed;
            !name.is_empty() && seen.insert(name.clone())
        });
        self.credential_profiles.truncate(CREDENTIAL_PROFILES_LIMIT);
    }

    /// 当前生效语言（`system` 按系统 locale 解析）。
    pub fn effective_lang(&self) -> &'static str {
        effective_lang(&self.lang)
    }
}

/// 原子保存设置（共享原子写：同目录 0600 临时文件 + fsync + rename）。
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("无法创建设置目录 {}：{err}", parent.display()))?;
    }
    let mut normalized = settings.clone();
    normalized.normalize();
    let mut json = serde_json::to_string_pretty(&normalized)
        .map_err(|err| format!("设置序列化失败：{err}"))?;
    json.push('\n');
    crate::fsutil::write_atomic(path, json.as_bytes(), Some(0o600))
        .map_err(|err| format!("无法写入设置文件 {}：{err}", path.display()))
}

/// 先持久化候选设置，成功后才写回 `settings`；失败时保持旧值不变。
pub fn update_and_persist(
    path: &Path,
    settings: &mut Settings,
    mutate: impl FnOnce(&mut Settings),
) -> Result<(), String> {
    let mut candidate = settings.clone();
    mutate(&mut candidate);
    candidate.normalize();
    save(path, &candidate)?;
    *settings = candidate;
    Ok(())
}

/// 开始长任务时记录未完成提示。
pub fn begin_last_task(settings: &mut Settings, label: &str, now_unix: u64) {
    let label = label.trim();
    settings.last_task = if label.is_empty() {
        None
    } else {
        Some(LastTask {
            label: label.to_string(),
            started_unix: now_unix,
        })
    };
}

/// 任务正常结束时清除未完成提示；只清除匹配标签，避免旧回调清掉新任务。
pub fn finish_last_task(settings: &mut Settings, label: &str) {
    if settings
        .last_task
        .as_ref()
        .is_some_and(|task| task.label == label.trim())
    {
        settings.last_task = None;
    }
}

/// 记录最近项目：去重、最新在前、最多 [`RECENT_LIMIT`] 条。
pub fn record_recent(settings: &mut Settings, path: &str, config: bool) {
    settings
        .recent_projects
        .retain(|item| !(item.path == path && item.config == config));
    settings.recent_projects.insert(
        0,
        RecentProject {
            path: path.to_string(),
            config,
        },
    );
    settings.recent_projects.truncate(RECENT_LIMIT);
}

/// 从最近项目移除。
pub fn remove_recent(settings: &mut Settings, path: &str, config: bool) {
    settings
        .recent_projects
        .retain(|item| !(item.path == path && item.config == config));
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_persist;
