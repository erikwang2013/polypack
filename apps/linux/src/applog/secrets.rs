//! 疑似机密值清洗：PEM、URL userinfo、平台令牌、Bearer、secret flag 与 key=value。

use crate::settings::is_secret_env_key;

/// 清洗疑似机密值：key=value / key: value、命令行参数、Bearer、URL userinfo、常见令牌形态、PEM。
pub fn scrub_secrets(input: &str) -> String {
    let text = scrub_pem(input);
    let text = scrub_url_userinfo(&text);
    let text = scrub_known_tokens(&text);
    let text = scrub_bearer(&text);
    let text = scrub_secret_flags(&text);
    scrub_key_values(&text)
}

fn scrub_pem(input: &str) -> String {
    if !input.contains("PRIVATE KEY") {
        return input.to_string();
    }
    let mut out: Vec<String> = Vec::new();
    let mut in_block = false;
    for line in input.lines() {
        if !in_block && line.contains("-----BEGIN ") && line.contains("PRIVATE KEY") {
            in_block = true;
            out.push("<redacted-pem>".to_string());
        } else if in_block {
            if line.contains("-----END ") {
                in_block = false;
            }
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

fn scrub_url_userinfo(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(index) = rest.find("://") {
        let split = index + 3;
        out.push_str(&rest[..split]);
        let after = &rest[split..];
        let end = after
            .char_indices()
            .find(|(_, ch)| {
                ch.is_whitespace()
                    || matches!(
                        ch,
                        '/' | '?' | '#' | '"' | '\'' | ')' | ']' | '}' | '>' | ','
                    )
            })
            .map(|(pos, _)| pos)
            .unwrap_or(after.len());
        let authority = &after[..end];
        if let Some(at) = authority.rfind('@')
            && authority[..at].contains(':')
        {
            out.push_str("<redacted>@");
            out.push_str(&authority[at + 1..]);
        } else {
            out.push_str(authority);
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn is_compact_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-')
}

/// 常见平台令牌形态的前缀与最短随机串长度。
const TOKEN_PREFIXES: &[(&str, usize)] = &[
    ("github_pat_", 22),
    ("ghp_", 20),
    ("gho_", 20),
    ("ghu_", 20),
    ("ghs_", 20),
    ("ghr_", 20),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 35),
    ("xoxb-", 10),
    ("xoxa-", 10),
    ("xoxp-", 10),
    ("xoxr-", 10),
    ("xoxs-", 10),
    ("glpat-", 20),
    ("sk-", 20),
    ("rk-", 20),
];

fn scrub_known_tokens(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let prev_is_token = i > 0 && is_compact_token_char(chars[i - 1]);
        let mut matched = None;
        if !prev_is_token {
            for (prefix, min_len) in TOKEN_PREFIXES {
                let plen = prefix.chars().count();
                if i + plen > chars.len() || !chars[i..i + plen].iter().copied().eq(prefix.chars())
                {
                    continue;
                }
                let mut end = i + plen;
                while end < chars.len() && is_compact_token_char(chars[end]) {
                    end += 1;
                }
                if end - (i + plen) >= *min_len {
                    matched = Some(end);
                    break;
                }
            }
        }
        if let Some(end) = matched {
            out.push_str("<redacted>");
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn is_value_stop(ch: char) -> bool {
    ch.is_whitespace()
        || ch.is_control()
        || matches!(
            ch,
            ',' | ';'
                | '&'
                | ')'
                | ']'
                | '}'
                | '"'
                | '\''
                | '`'
                | '<'
                | '>'
                | '|'
                | '，'
                | '。'
                | '；'
                | '）'
        )
}

fn scrub_bearer(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let boundary = i == 0 || !chars[i - 1].is_ascii_alphanumeric();
        if boundary && i + 6 <= chars.len() {
            let word: String = chars[i..i + 6].iter().collect();
            let after_word = chars.get(i + 6).copied();
            if word.eq_ignore_ascii_case("bearer")
                && after_word.is_none_or(|ch| ch == ' ' || ch == '\t')
            {
                out.push_str(&word);
                let mut j = i + 6;
                while j < chars.len() && matches!(chars[j], ' ' | '\t') {
                    out.push(chars[j]);
                    j += 1;
                }
                let start = j;
                while j < chars.len() && !is_value_stop(chars[j]) {
                    j += 1;
                }
                if j > start {
                    out.push_str("<redacted>");
                }
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_secret_key_name(raw: &str) -> bool {
    let trimmed = raw
        .trim_matches(|ch| ch == '"' || ch == '\'')
        .trim_start_matches('-');
    if trimmed.is_empty() {
        return false;
    }
    let normalized = trimmed.to_ascii_lowercase().replace('-', "_");
    let last = normalized.rsplit('.').next().unwrap_or(&normalized);
    is_secret_env_key(last) || is_secret_env_key(&normalized)
}

fn is_key_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.')
}

fn scrub_key_values(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let boundary = i == 0 || !is_key_char(chars[i - 1]);
        if is_key_char(ch) && boundary {
            let start = i;
            while i < chars.len() && is_key_char(chars[i]) {
                i += 1;
            }
            let key: String = chars[start..i].iter().collect();
            // 键后允许空格 / 引号，再跟 `=`, `:`, `=>`, `:=`。
            let mut probe = i;
            while probe < chars.len() && matches!(chars[probe], ' ' | '\t' | '"' | '\'') {
                probe += 1;
            }
            let separator = chars
                .get(probe)
                .copied()
                .filter(|ch| matches!(ch, '=' | ':'));
            if let Some(sep) = separator
                && is_secret_key_name(&key)
            {
                let mut value = probe + 1;
                while value < chars.len() && matches!(chars[value], ' ' | '\t') {
                    value += 1;
                }
                if sep == '=' && chars.get(value) == Some(&'>') {
                    value += 1;
                    while value < chars.len() && matches!(chars[value], ' ' | '\t') {
                        value += 1;
                    }
                }
                out.extend(&chars[start..value]);
                if value < chars.len() {
                    let quote = chars[value];
                    if matches!(quote, '"' | '\'') {
                        let mut end = value + 1;
                        while end < chars.len() && chars[end] != quote && chars[end] != '\n' {
                            end += 1;
                        }
                        out.push(quote);
                        out.push_str("<redacted>");
                        if end < chars.len() && chars[end] == quote {
                            out.push(quote);
                            end += 1;
                        }
                        i = end;
                    } else {
                        let mut end = value;
                        while end < chars.len() && !is_value_stop(chars[end]) {
                            end += 1;
                        }
                        if end > value {
                            out.push_str("<redacted>");
                        }
                        i = end;
                    }
                } else {
                    i = value;
                }
                continue;
            }
            out.extend(&chars[start..i]);
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out
}

/// `--token value` 形式的独立 flag：值替换为 `<redacted>`。
fn scrub_secret_flags(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '-'
            && chars.get(i + 1) == Some(&'-')
            && (i == 0 || chars[i - 1].is_whitespace())
        {
            let start = i;
            let mut end = i + 2;
            while end < chars.len() && !chars[end].is_whitespace() {
                end += 1;
            }
            let flag: String = chars[start..end].iter().collect();
            let flag_name = flag.split('=').next().unwrap_or(&flag);
            out.push_str(&flag);
            let mut next = end;
            let mut spaces = String::new();
            while next < chars.len() && chars[next].is_whitespace() {
                spaces.push(chars[next]);
                next += 1;
            }
            // `--flag=value` 由 key=value 清洗处理；这里处理空格分隔的 `--flag value`。
            if !flag.contains('=') && is_secret_key_name(flag_name) && next < chars.len() {
                let mut value_end = next;
                while value_end < chars.len() && !is_value_stop(chars[value_end]) {
                    value_end += 1;
                }
                out.push_str(&spaces);
                if value_end > next {
                    out.push_str("<redacted>");
                    i = value_end;
                } else {
                    i = next;
                }
                continue;
            }
            out.push_str(&spaces);
            i = next;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
