//! UI 文案表：内嵌 `apps/shared/ui-strings.json`（中英唯一真源）。

use std::collections::HashMap;

use serde::Deserialize;

const RAW: &str = include_str!("../../shared/ui-strings.json");

#[derive(Deserialize)]
struct StringsFile {
    strings: HashMap<String, Entry>,
}

#[derive(Deserialize, Clone)]
struct Entry {
    zh: String,
    en: String,
}

/// 已加载的文案表。
pub struct Strings {
    table: HashMap<String, Entry>,
}

impl Strings {
    /// 从内嵌 JSON 加载文案表。
    pub fn load() -> Self {
        let file: StringsFile =
            serde_json::from_str(RAW).expect("apps/shared/ui-strings.json 必须是合法 JSON");
        Self {
            table: file.strings,
        }
    }

    /// 按语言取文案；`lang` 为 `zh` 时取中文，其余取英文；缺键时回退为键名本身。
    pub fn get(&self, lang: &str, key: &str) -> String {
        match self.table.get(key) {
            Some(entry) if lang == "zh" => entry.zh.clone(),
            Some(entry) => entry.en.clone(),
            None => key.to_string(),
        }
    }

    /// 取文案并替换 `{name}` 占位符。
    pub fn format(&self, lang: &str, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.get(lang, key);
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    /// 文案表是否包含某个键。
    pub fn has(&self, key: &str) -> bool {
        self.table.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_zh_and_en_values() {
        let strings = Strings::load();
        assert_eq!(strings.get("zh", "nav.home"), "首页");
        assert_eq!(strings.get("en", "nav.home"), "Home");
        assert_eq!(strings.get("zh", "history.status_success"), "成功");
        assert_eq!(strings.get("en", "history.status_success"), "Success");
        // 未知语言回退英文
        assert_eq!(strings.get("fr", "nav.home"), "Home");
    }

    #[test]
    fn missing_key_falls_back_to_key() {
        let strings = Strings::load();
        assert_eq!(strings.get("zh", "no.such.key"), "no.such.key");
        assert_eq!(strings.get("en", "no.such.key"), "no.such.key");
        assert!(!strings.has("no.such.key"));
        assert!(strings.has("nav.settings"));
    }

    #[test]
    fn format_replaces_placeholders() {
        let strings = Strings::load();
        let text = strings.format("en", "build.start_button", &[("count", "2")]);
        assert_eq!(text, "Build 2 targets");
        let zh = strings.format("zh", "build.start_button", &[("count", "2")]);
        assert_eq!(zh, "构建 2 个目标");
    }

    #[test]
    fn every_key_has_non_empty_zh_and_en() {
        let strings = Strings::load();
        assert!(strings.table.len() >= 200);
        for (key, entry) in &strings.table {
            assert!(!entry.zh.trim().is_empty(), "key {key} 缺中文");
            assert!(!entry.en.trim().is_empty(), "key {key} 缺英文");
        }
    }
}
