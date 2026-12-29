//! 路径脱敏：工程根 → 相对路径，家目录 → `~`，其他绝对宿主路径 → `<path>`。

use std::path::Path;

/// 文本脱敏入口：清洗机密值并把绝对宿主路径替换为相对 / `~` / `<path>`。
pub fn scrub_text(input: &str, root: Option<&Path>) -> String {
    let cleaned = crate::applog::secrets::scrub_secrets(input);
    redact_paths(&cleaned, root)
}

fn is_path_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.')
}

fn replace_path_prefix(text: &str, prefix: &str, slash_replacement: &str, exact: &str) -> String {
    if prefix.is_empty() || prefix == "/" {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(prefix) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + prefix.len()..];
        match after.chars().next() {
            Some('/') => {
                out.push_str(slash_replacement);
                rest = &after[1..];
            }
            None => {
                out.push_str(exact);
                rest = after;
            }
            Some(ch) if !is_path_continue(ch) => {
                out.push_str(exact);
                rest = after;
            }
            _ => {
                out.push_str(prefix);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn home_dir() -> Option<String> {
    std::env::var("HOME")
        .ok()
        .map(|home| home.trim_end_matches('/').to_string())
        .filter(|home| !home.is_empty())
}

fn redact_paths(input: &str, root: Option<&Path>) -> String {
    let mut text = input.to_string();
    if let Some(root) = root {
        let mut variants = Vec::new();
        let raw = root.to_string_lossy().trim_end_matches('/').to_string();
        if !raw.is_empty() {
            variants.push(raw);
        }
        if let Ok(canon) = std::fs::canonicalize(root) {
            let canon = canon.to_string_lossy().trim_end_matches('/').to_string();
            if !canon.is_empty() && !variants.contains(&canon) {
                variants.push(canon);
            }
        }
        for variant in variants {
            text = replace_path_prefix(&text, &variant, "", ".");
        }
    }
    if let Some(home) = home_dir() {
        text = replace_path_prefix(&text, &home, "~/", "~");
    }
    scrub_host_paths(&text)
}

fn is_path_start(chars: &[char], index: usize) -> bool {
    if index + 1 >= chars.len() {
        return false;
    }
    if index == 0 {
        return true;
    }
    let prev = chars[index - 1];
    !(prev.is_ascii_alphanumeric() || matches!(prev, '_' | '-' | '.' | '~' | ':' | '/' | '\\'))
}

fn is_path_stop(ch: char) -> bool {
    ch.is_whitespace()
        || ch.is_control()
        || matches!(
            ch,
            '"' | '\''
                | '`'
                | ')'
                | ']'
                | '}'
                | '>'
                | '<'
                | ','
                | ';'
                | '&'
                | '|'
                | '，'
                | '。'
                | '；'
                | '）'
                | '】'
                | '：'
                | '、'
        )
}

fn strip_user_home(token: &str) -> Option<&str> {
    if let Some(rest) = token.strip_prefix("/root/") {
        return Some(rest);
    }
    for prefix in ["/home/", "/Users/"] {
        if let Some(rest) = token.strip_prefix(prefix) {
            return Some(rest.split_once('/').map(|(_, tail)| tail).unwrap_or(""));
        }
    }
    None
}

fn scrub_host_paths(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        // Windows 盘符路径：`C:\Users\...` / `C:/Users/...`
        if ch.is_ascii_alphabetic()
            && i + 2 < chars.len()
            && chars[i + 1] == ':'
            && matches!(chars[i + 2], '\\' | '/')
            && (i == 0 || !is_path_continue(chars[i - 1]))
        {
            let mut end = i + 3;
            while end < chars.len() && !is_path_stop(chars[end]) {
                end += 1;
            }
            out.push_str("<path>");
            i = end;
            continue;
        }
        if ch == '/' && is_path_start(&chars, i) {
            let mut end = i;
            while end < chars.len() && !is_path_stop(chars[end]) {
                end += 1;
            }
            let token: String = chars[i..end].iter().collect();
            if token.starts_with("//") {
                out.push_str(&token);
            } else if let Some(tail) = strip_user_home(&token) {
                out.push('~');
                if !tail.is_empty() {
                    out.push('/');
                    out.push_str(tail);
                }
            } else {
                out.push_str("<path>");
            }
            i = end;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}
