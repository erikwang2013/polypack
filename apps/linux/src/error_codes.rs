//! 错误码 → 中英标题与修复动作：内嵌 `apps/shared/error-codes.json`。

use std::collections::HashMap;

use serde::Deserialize;

const RAW: &str = include_str!("../../shared/error-codes.json");

#[derive(Deserialize, Clone)]
struct Entry {
    zh: String,
    en: String,
    action: String,
}

#[derive(Deserialize)]
struct CodesFile {
    prefixes: HashMap<String, Entry>,
    codes: HashMap<String, Entry>,
}

/// 面向用户的错误标题与动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorInfo {
    pub title: String,
    pub action: String,
}

/// 从 stderr 兜底解析出的诊断。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StderrDiagnostic {
    pub code: String,
    pub message: String,
}

/// 已加载的错误码表。
pub struct ErrorCodes {
    prefixes: HashMap<String, Entry>,
    codes: HashMap<String, Entry>,
}

impl ErrorCodes {
    /// 加载内嵌错误码表。
    pub fn load() -> Self {
        let file: CodesFile =
            serde_json::from_str(RAW).expect("apps/shared/error-codes.json 必须是合法 JSON");
        Self {
            prefixes: file.prefixes,
            codes: file.codes,
        }
    }

    /// 精确查 `codes[code]`，否则查前缀 `prefixes[E_<模块>]`；都没有返回 `None`。
    pub fn describe(&self, code: &str, lang: &str) -> Option<ErrorInfo> {
        if let Some(entry) = self.codes.get(code) {
            return Some(entry.info(lang));
        }
        let prefix = prefix_of(code)?;
        self.prefixes.get(prefix).map(|entry| entry.info(lang))
    }

    /// 是否存在精确或前缀匹配（测试 / 校验用）。
    pub fn knows(&self, code: &str) -> bool {
        self.codes.contains_key(code)
            || prefix_of(code).is_some_and(|prefix| self.prefixes.contains_key(prefix))
    }
}

impl Entry {
    fn info(&self, lang: &str) -> ErrorInfo {
        ErrorInfo {
            title: if lang == "zh" {
                self.zh.clone()
            } else {
                self.en.clone()
            },
            action: self.action.clone(),
        }
    }
}

/// 从稳定错误码提取模块前缀：`polypack::E_CFG_0002` → `E_CFG`。
pub fn prefix_of(code: &str) -> Option<&str> {
    let stripped = code.strip_prefix("polypack::").unwrap_or(code);
    let (prefix, digits) = stripped.rsplit_once('_')?;
    if digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()) && prefix.starts_with("E_") {
        Some(prefix)
    } else {
        None
    }
}

/// 判断是否为 `polypack::E_<模块>_<四位数字>` 形态的稳定错误码。
pub fn is_stable_code(code: &str) -> bool {
    let Some(rest) = code.strip_prefix("polypack::E_") else {
        return false;
    };
    let Some((module, digits)) = rest.rsplit_once('_') else {
        return false;
    };
    !module.is_empty()
        && module.bytes().all(|b| b.is_ascii_uppercase())
        && digits.len() == 4
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// 从 stderr 尾部取最后一条 `[polypack::E_XXX_0000] 消息` 诊断行。
pub fn parse_stderr_diagnostic(stderr: &str) -> Option<StderrDiagnostic> {
    let mut found = None;
    for line in stderr.lines() {
        let line = line.trim_end();
        let Some(rest) = line.strip_prefix('[') else {
            continue;
        };
        let Some((code, message)) = rest.split_once("] ") else {
            continue;
        };
        if is_stable_code(code) {
            found = Some(StderrDiagnostic {
                code: code.to_string(),
                message: message.to_string(),
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_code_lookup_zh_and_en() {
        let codes = ErrorCodes::load();
        let zh = codes.describe("polypack::E_COMPILE_0001", "zh").unwrap();
        assert_eq!(zh.title, "核心 crate 编译失败");
        assert_eq!(zh.action, "retry");
        let en = codes.describe("polypack::E_COMPILE_0001", "en").unwrap();
        assert_eq!(en.title, "Core crate compilation failed");
        assert_eq!(en.action, "retry");
    }

    #[test]
    fn prefix_fallback_then_none() {
        let codes = ErrorCodes::load();
        let info = codes.describe("polypack::E_BND_9999", "zh").unwrap();
        assert_eq!(info.title, "打包");
        assert_eq!(info.action, "open_env");
        let info = codes.describe("E_WEB_9999", "en").unwrap();
        assert_eq!(info.title, "UI build");
        assert_eq!(info.action, "fix_project");
        assert!(codes.describe("polypack::E_NOPE_0001", "en").is_none());
        assert!(codes.describe("garbage", "en").is_none());
        assert!(codes.describe("", "zh").is_none());
    }

    #[test]
    fn prefix_of_extracts_module() {
        assert_eq!(prefix_of("polypack::E_CFG_0002"), Some("E_CFG"));
        assert_eq!(prefix_of("E_PUBLISH_0001"), Some("E_PUBLISH"));
        assert_eq!(prefix_of("polypack::E_CFG"), None);
        assert_eq!(prefix_of("E_CFG_12"), None);
    }

    #[test]
    fn every_registered_code_describes_in_both_languages() {
        let codes = ErrorCodes::load();
        assert!(codes.codes.len() >= 80);
        for code in codes.codes.keys() {
            for lang in ["zh", "en"] {
                let info = codes.describe(code, lang).expect("错误码可描述");
                assert!(!info.title.is_empty());
                assert!(!info.action.is_empty());
            }
        }
    }

    #[test]
    fn stderr_diagnostic_takes_last_matching_line() {
        let stderr = "warning: something\n[polypack::E_CFG_0002] 第一条\nnoise\n[polypack::E_INIT_0001] 第二条（修复提示：换目录）\n";
        let parsed = parse_stderr_diagnostic(stderr).unwrap();
        assert_eq!(parsed.code, "polypack::E_INIT_0001");
        assert_eq!(parsed.message, "第二条（修复提示：换目录）");
        assert!(parse_stderr_diagnostic("plain error\n").is_none());
        assert!(parse_stderr_diagnostic("[not-a-code] msg").is_none());
        assert!(is_stable_code("polypack::E_CFG_0002"));
        assert!(!is_stable_code("polypack::E_cfg_0002"));
    }
}
