//! 单应用配置的字段补丁（包信息 / 界面 / 核心 / 目标 / 发布 / 预算 / 保留策略）。

use toml_edit::{Array, Item, Table, Value};

use super::doc::{
    ProjectDoc, get_str, get_u32, get_u64, remove_key, section, set_value, table_mut,
};
use super::{
    DEFAULT_BUDGET_POLICY, DEFAULT_RETENTION_ARTIFACT_BUILDS, DEFAULT_RETENTION_CACHE_DAYS,
    DEFAULT_RETENTION_CACHE_GIB,
};

/// 预算输入解析错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetInputError {
    Invalid,
    NotPositive,
    TooLarge,
}

/// 解析十六进制颜色（`#rgb` 或 `#rrggbb`），返回小写 `#rrggbb`。
pub fn normalize_hex_color(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let hex = trimmed.strip_prefix('#')?;
    if !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let full = match hex.len() {
        3 => hex
            .chars()
            .map(|ch| format!("{ch}{ch}"))
            .collect::<String>(),
        6 => hex.to_string(),
        _ => return None,
    };
    Some(format!("#{}", full.to_ascii_lowercase()))
}

/// 1 MiB 的字节数（预算输入以 MB 展示与编辑）。
pub const MIB: u64 = 1024 * 1024;

/// 字节 → MB 展示文本（整数 MB 不带小数；非整数保留最多 6 位小数）。
pub fn format_budget_mb(bytes: u64) -> String {
    if bytes.is_multiple_of(MIB) {
        return (bytes / MIB).to_string();
    }
    let mut text = format!("{:.6}", bytes as f64 / MIB as f64);
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

/// 解析预算输入：留空 = 不设门禁；`123B` / `123 bytes` = 字节；其余按 MB（可小数）。
pub fn parse_budget_size_input(text: &str) -> Result<Option<u64>, BudgetInputError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(bytes) = lower
        .strip_suffix("bytes")
        .or_else(|| lower.strip_suffix('b'))
    {
        let parsed: u64 = bytes
            .trim()
            .parse()
            .map_err(|_| BudgetInputError::Invalid)?;
        return if parsed == 0 {
            Err(BudgetInputError::NotPositive)
        } else {
            Ok(Some(parsed))
        };
    }
    let mb: f64 = trimmed.parse().map_err(|_| BudgetInputError::Invalid)?;
    if !mb.is_finite() {
        return Err(BudgetInputError::Invalid);
    }
    if mb <= 0.0 {
        return Err(BudgetInputError::NotPositive);
    }
    let bytes = (mb * MIB as f64).round();
    if bytes > i64::MAX as f64 {
        return Err(BudgetInputError::TooLarge);
    }
    if bytes < 1.0 {
        return Err(BudgetInputError::NotPositive);
    }
    Ok(Some(bytes as u64))
}

impl ProjectDoc {
    fn app_str(&self, section_name: &str, key: &str) -> String {
        section(&self.doc, section_name)
            .and_then(|table| get_str(table, key))
            .unwrap_or_default()
    }

    fn set_app_str(&mut self, section_name: &str, key: &str, value: &str) -> Result<(), String> {
        let table = table_mut(&mut self.doc, section_name, false)?;
        set_value(table, key, Value::from(value))
    }

    pub fn package_name(&self) -> String {
        self.app_str("package", "name")
    }

    pub fn set_package_name(&mut self, value: &str) -> Result<(), String> {
        self.set_app_str("package", "name", value)
    }

    pub fn package_version(&self) -> String {
        self.app_str("package", "version")
    }

    pub fn set_package_version(&mut self, value: &str) -> Result<(), String> {
        self.set_app_str("package", "version", value)
    }

    pub fn ui_framework(&self) -> String {
        self.app_str("ui", "framework")
    }

    pub fn set_ui_framework(&mut self, value: &str) -> Result<(), String> {
        self.set_app_str("ui", "framework", value)
    }

    pub fn ui_entry(&self) -> String {
        self.app_str("ui", "entry")
    }

    pub fn set_ui_entry(&mut self, value: &str) -> Result<(), String> {
        self.set_app_str("ui", "entry", value)
    }

    pub fn ui_theme_color(&self) -> Option<String> {
        section(&self.doc, "ui").and_then(|table| get_str(table, "theme_color"))
    }

    /// 设置 theme_color；空字符串表示移除该键（回落到缺省品牌橙）。
    pub fn set_ui_theme_color(&mut self, value: &str) -> Result<(), String> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            remove_key(&mut self.doc, "ui", "theme_color");
            return Ok(());
        }
        self.set_app_str("ui", "theme_color", trimmed)
    }

    pub fn core_crate(&self) -> String {
        self.app_str("core", "crate")
    }

    pub fn set_core_crate(&mut self, value: &str) -> Result<(), String> {
        self.set_app_str("core", "crate", value)
    }

    fn targets_table(&self) -> Option<&Table> {
        section(&self.doc, "targets")
    }

    /// 已声明的 `[targets.*]` 目标 id（保持文件中的声明顺序）。
    pub fn declared_targets(&self) -> Vec<String> {
        self.targets_table()
            .map(|table| table.iter().map(|(key, _)| key.to_string()).collect())
            .unwrap_or_default()
    }

    pub fn target_format(&self, id: &str) -> Option<String> {
        self.targets_table()
            .and_then(|table| table.get(id))
            .and_then(Item::as_table)
            .and_then(|target| get_str(target, "format"))
    }

    /// `[targets.<id>]` 中除 `format` 之外的键（删除该段前需确认）。
    pub fn target_extra_keys(&self, id: &str) -> Vec<String> {
        self.targets_table()
            .and_then(|table| table.get(id))
            .and_then(Item::as_table)
            .map(|target| {
                target
                    .iter()
                    .map(|(key, _)| key.to_string())
                    .filter(|key| key != "format")
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 设置 `[targets.<id>].format`；目标段不存在时创建（保留段内其他键）。
    pub fn set_target_format(&mut self, id: &str, format: &str) -> Result<(), String> {
        let targets = table_mut(&mut self.doc, "targets", true)?;
        if !targets.contains_key(id) {
            let mut target = Table::new();
            set_value(&mut target, "format", Value::from(format))?;
            targets.insert(id, Item::Table(target));
            return Ok(());
        }
        match targets.get_mut(id) {
            Some(Item::Table(target)) => set_value(target, "format", Value::from(format)),
            Some(_) => Err(format!("[targets.{id}] 不是 TOML 表")),
            None => unreachable!("上一步已检查存在性"),
        }
    }

    /// 移除 `[targets.<id>].format` 覆盖（回落到 CLI 默认格式），保留段内其他键。
    pub fn remove_target_format(&mut self, id: &str) -> Result<(), String> {
        if let Some(Item::Table(targets)) = self.doc.as_table_mut().get_mut("targets")
            && let Some(Item::Table(target)) = targets.get_mut(id)
        {
            target.remove("format");
        }
        Ok(())
    }

    /// 从目标目录添加 `[targets.<id>]`（写入默认格式）。
    pub fn add_target(&mut self, id: &str, default_format: &str) -> Result<(), String> {
        if id.trim().is_empty() {
            return Err("目标 id 不能为空".to_string());
        }
        let targets = table_mut(&mut self.doc, "targets", true)?;
        if targets.contains_key(id) {
            return Err(format!("目标 {id} 已声明"));
        }
        let mut target = Table::new();
        if !default_format.is_empty() {
            set_value(&mut target, "format", Value::from(default_format))?;
        }
        targets.insert(id, Item::Table(target));
        Ok(())
    }

    /// 删除整个 `[targets.<id>]` 段（其他目标与注释不受影响）。
    pub fn remove_target(&mut self, id: &str) -> Result<(), String> {
        if let Some(Item::Table(targets)) = self.doc.as_table_mut().get_mut("targets") {
            targets.remove(id);
        }
        Ok(())
    }

    pub fn publish_stores(&self) -> Vec<String> {
        section(&self.doc, "publish")
            .and_then(|table| table.get("stores"))
            .and_then(Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_publish_stores(&mut self, stores: &[String]) -> Result<(), String> {
        let table = table_mut(&mut self.doc, "publish", false)?;
        let mut array = Array::new();
        for store in stores {
            let trimmed = store.trim();
            if !trimmed.is_empty() {
                array.push(trimmed);
            }
        }
        set_value(table, "stores", Value::Array(array))
    }

    pub fn budget_size(&self) -> Option<u64> {
        section(&self.doc, "budget").and_then(|table| get_u64(table, "size"))
    }

    /// 设置体积上限（字节）；`None` 移除 `size` 键。
    pub fn set_budget_size(&mut self, bytes: Option<u64>) -> Result<(), String> {
        match bytes {
            None => {
                remove_key(&mut self.doc, "budget", "size");
                Ok(())
            }
            Some(bytes) => {
                let value =
                    i64::try_from(bytes).map_err(|_| "体积预算超出 TOML 整数上限".to_string())?;
                let table = table_mut(&mut self.doc, "budget", false)?;
                set_value(table, "size", Value::from(value))
            }
        }
    }

    pub fn budget_policy(&self) -> String {
        section(&self.doc, "budget")
            .and_then(|table| get_str(table, "policy"))
            .unwrap_or_else(|| DEFAULT_BUDGET_POLICY.to_string())
    }

    pub fn set_budget_policy(&mut self, policy: &str) -> Result<(), String> {
        let table = table_mut(&mut self.doc, "budget", false)?;
        set_value(table, "policy", Value::from(policy))
    }

    fn retention_value(&self, key: &str, default: u32) -> u32 {
        section(&self.doc, "retention")
            .and_then(|table| get_u32(table, key))
            .unwrap_or(default)
    }

    fn set_retention_value(&mut self, key: &str, value: u32) -> Result<(), String> {
        let table = table_mut(&mut self.doc, "retention", false)?;
        set_value(table, key, Value::from(i64::from(value)))
    }

    pub fn retention_cache_days(&self) -> u32 {
        self.retention_value("cache_days", DEFAULT_RETENTION_CACHE_DAYS)
    }

    pub fn set_retention_cache_days(&mut self, value: u32) -> Result<(), String> {
        self.set_retention_value("cache_days", value)
    }

    pub fn retention_cache_gib(&self) -> u32 {
        self.retention_value("cache_gib", DEFAULT_RETENTION_CACHE_GIB)
    }

    pub fn set_retention_cache_gib(&mut self, value: u32) -> Result<(), String> {
        self.set_retention_value("cache_gib", value)
    }

    pub fn retention_artifact_builds(&self) -> u32 {
        self.retention_value("artifact_builds", DEFAULT_RETENTION_ARTIFACT_BUILDS)
    }

    pub fn set_retention_artifact_builds(&mut self, value: u32) -> Result<(), String> {
        self.set_retention_value("artifact_builds", value)
    }
}
