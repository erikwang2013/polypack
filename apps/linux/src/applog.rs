//! 应用日志：进程内环形缓冲、脱敏、最小磁盘日志与脱敏诊断包导出。
//!
//! 只记录 GUI 动作与 sidecar 调用（argv 参数，不含环境变量值）；所有内容在入库前都会
//! 剥掉工程 / 家目录绝对路径并清洗疑似机密值。磁盘日志位于
//! `${XDG_STATE_HOME:-~/.local/state}/polypack-app/logs/app.log`，0600、超 1 MiB 轮转 `.1`。

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::doctor::DoctorReport;

mod redact;
mod secrets;

pub use redact::scrub_text;
pub use secrets::scrub_secrets;

/// 进程内日志环形缓冲容量。
pub const RING_CAP: usize = 1000;
/// 单条日志保存的 stderr 尾部最大字符数。
pub const STDERR_TAIL_CHARS: usize = 2000;
/// 磁盘日志单文件上限；超过后轮转到 `.1`。
pub const LOG_MAX_BYTES: u64 = 1024 * 1024;
/// 诊断包 / 日志页保留的最近磁盘日志行数。
pub const DISK_TAIL_LINES: usize = 200;

/// 一条日志记录。`command` 为 sidecar argv 拼接（已脱敏，不含环境变量值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub ts: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr_tail: Option<String>,
    pub message: String,
}

/// 有界日志环形缓冲。
#[derive(Debug, Clone)]
pub struct RingBuffer {
    cap: usize,
    entries: VecDeque<LogEntry>,
}

impl RingBuffer {
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            entries: VecDeque::new(),
        }
    }

    pub fn push(&mut self, entry: LogEntry) {
        while self.entries.len() >= self.cap {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

static RING: OnceLock<Mutex<RingBuffer>> = OnceLock::new();
static DISK_ENABLED: AtomicBool = AtomicBool::new(false);
/// 串行化环形缓冲写入与磁盘追加/轮转，避免并发写交错。
static APPEND_LOCK: Mutex<()> = Mutex::new(());

fn ring() -> &'static Mutex<RingBuffer> {
    RING.get_or_init(|| Mutex::new(RingBuffer::new(RING_CAP)))
}

/// 启用磁盘日志（由 UI 启动时调用；测试默认不写用户状态目录）。
pub fn enable_disk_log() {
    DISK_ENABLED.store(true, Ordering::SeqCst);
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// 日志文件路径：`${XDG_STATE_HOME:-$HOME/.local/state}/polypack-app/logs/app.log`。
pub fn default_log_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".local").join("state"))
        })
        .unwrap_or_else(|| PathBuf::from(".local").join("state"));
    base.join("polypack-app").join("logs").join("app.log")
}

/// 记录一条 GUI 动作日志（自动脱敏）。
pub fn record_gui(message: &str) {
    let entry = sanitize_entry(
        LogEntry {
            ts: now_ms(),
            source: "gui".to_string(),
            command: None,
            exit_code: None,
            stderr_tail: None,
            message: message.to_string(),
        },
        None,
    );
    push_entry(entry);
}

/// 记录一次 sidecar 调用：只记录 argv、退出码与 stderr 尾部，绝不记录环境变量值。
pub fn record_sidecar(
    args: &[String],
    cwd: Option<&Path>,
    exit_code: Option<i32>,
    stderr: &str,
    message: &str,
) {
    // 契约约定 cwd 即工程根；把工程内绝对路径转成相对路径再入库。
    let root = cwd.filter(|dir| dir.is_absolute());
    let command = args
        .iter()
        .map(|arg| scrub_text(arg, root))
        .collect::<Vec<_>>()
        .join(" ");
    let entry = sanitize_entry(
        LogEntry {
            ts: now_ms(),
            source: "sidecar".to_string(),
            command: Some(command),
            exit_code,
            stderr_tail: tail_chars(stderr, STDERR_TAIL_CHARS),
            message: message.to_string(),
        },
        root,
    );
    push_entry(entry);
}

fn push_entry(entry: LogEntry) {
    let _guard = APPEND_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    if let Ok(mut ring) = ring().lock() {
        ring.push(entry.clone());
    }
    if DISK_ENABLED.load(Ordering::SeqCst) {
        let _ = append_disk_locked(&default_log_path(), &entry);
    }
}

/// 当前进程内日志快照（旧 → 新）。
pub fn entries() -> Vec<LogEntry> {
    ring().lock().map(|ring| ring.entries()).unwrap_or_default()
}

/// 最近日志行（旧 → 新）：优先磁盘日志尾部，磁盘不可用时退回内存环形缓冲。
pub fn recent_lines(limit: usize) -> Vec<String> {
    let disk = read_disk_tail(&default_log_path(), limit);
    if !disk.is_empty() {
        return disk;
    }
    let all = entries();
    let start = all.len().saturating_sub(limit);
    all[start..]
        .iter()
        .map(|entry| format_entry_line(&sanitize_entry(entry.clone(), None)))
        .collect()
}

/// 向指定路径追加一条脱敏日志（单行、0600、不跟随符号链接、超过 1 MiB 先轮转到 `.1`）。
pub fn append_disk(path: &Path, entry: &LogEntry) -> std::io::Result<()> {
    let _guard = APPEND_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    append_disk_locked(path, entry)
}

fn append_disk_locked(path: &Path, entry: &LogEntry) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "log path is a symlink",
            ));
        }
        Ok(meta) if meta.len() > LOG_MAX_BYTES => {
            let rotated = path.with_extension("log.1");
            std::fs::rename(path, &rotated)?;
            if let Some(parent) = path.parent()
                && let Ok(dir) = std::fs::File::open(parent)
            {
                let _ = dir.sync_all();
            }
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    writeln!(file, "{}", format_entry_line(entry))?;
    Ok(())
}

/// 读取磁盘日志末尾至多 `max_lines` 行（不跟随符号链接）。
pub fn read_disk_tail(path: &Path, max_lines: usize) -> Vec<String> {
    if let Ok(meta) = std::fs::symlink_metadata(path)
        && !meta.file_type().is_file()
    {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..]
        .iter()
        .map(|line| (*line).to_string())
        .collect()
}

/// 写脱敏诊断包 / 导出文件（共享原子写，强制 0600）。
pub fn write_export(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("无法创建目录 {}：{err}", parent.display()))?;
    }
    crate::fsutil::write_atomic(path, text.as_bytes(), Some(0o600))
        .map_err(|err| format!("无法写入 {}：{err}", path.display()))
}

/// 单行日志文本：时间、来源、命令、退出码、消息、stderr 尾部。
pub fn format_entry_line(entry: &LogEntry) -> String {
    let mut parts = vec![
        crate::history::format_timestamp(entry.ts),
        format!("[{}]", entry.source),
    ];
    if let Some(command) = &entry.command
        && !command.trim().is_empty()
    {
        parts.push(format!("cmd={command}"));
    }
    if let Some(code) = entry.exit_code {
        parts.push(format!("exit={code}"));
    }
    parts.push(format!("msg={}", one_line(&entry.message)));
    if let Some(tail) = &entry.stderr_tail
        && !tail.trim().is_empty()
    {
        parts.push(format!("stderr={}", one_line(tail)));
    }
    parts.join(" ")
}

fn one_line(text: &str) -> String {
    text.replace('\r', "")
        .replace('\n', "\\n")
        .trim()
        .to_string()
}

fn tail_chars(text: &str, max_chars: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let count = trimmed.chars().count();
    if count <= max_chars {
        Some(trimmed.to_string())
    } else {
        Some(trimmed.chars().skip(count - max_chars).collect())
    }
}

/// 脱敏一条日志：命令 / 消息 / stderr 统一清理路径与疑似机密值。
pub fn sanitize_entry(mut entry: LogEntry, root: Option<&Path>) -> LogEntry {
    entry.command = entry.command.as_deref().map(|text| scrub_text(text, root));
    entry.message = scrub_text(&entry.message, root);
    entry.stderr_tail = entry
        .stderr_tail
        .as_deref()
        .map(|text| scrub_text(text, root))
        .and_then(|text| tail_chars(&text, STDERR_TAIL_CHARS));
    entry
}

/// 设置摘要（只含非机密项：语言、外观、模式、默认 profile、启动行为、更新渠道、PATH 补全与 env_override 键名，绝不含值）。
#[derive(Debug, Clone)]
pub struct DiagnosticsSettings<'a> {
    pub lang: &'a str,
    pub effective_lang: &'a str,
    pub theme: &'a str,
    pub mode: &'a str,
    pub notifications: bool,
    pub default_profile: &'a str,
    pub startup: &'a str,
    pub update_channel: &'a str,
    pub extra_path: &'a [String],
    pub env_override_keys: &'a [String],
    /// 生效 PATH 来源（只读快照；路径会经 `scrub_text` 脱敏）。
    pub path_sources: &'a str,
}

/// 诊断包输入。
pub struct DiagnosticsInput<'a> {
    pub app_version: &'a str,
    pub cli_version: Option<&'a str>,
    pub os: &'a str,
    pub arch: &'a str,
    pub settings: DiagnosticsSettings<'a>,
    pub doctor: Option<&'a DoctorReport>,
    pub entries: &'a [LogEntry],
    pub disk_lines: &'a [String],
    pub root: Option<&'a Path>,
}

/// 构造脱敏诊断 JSON（版本、系统、设置非机密摘要、CLI 版本、体检摘要、最近日志）。
pub fn build_diagnostics(input: &DiagnosticsInput<'_>) -> String {
    let scrub = |text: &str| scrub_text(text, input.root);
    let app = json!({
        "version": scrub(input.app_version),
        "os": scrub(input.os),
        "arch": scrub(input.arch),
    });
    let cli = json!({ "version": input.cli_version.map(scrub) });
    let extra_path: Vec<String> = input
        .settings
        .extra_path
        .iter()
        .map(|path| scrub(path))
        .collect();
    let env_keys: Vec<String> = input
        .settings
        .env_override_keys
        .iter()
        .map(|key| scrub(key))
        .collect();
    let path_sources = scrub(input.settings.path_sources);
    let settings = json!({
        "lang": input.settings.lang,
        "effective_lang": input.settings.effective_lang,
        "theme": input.settings.theme,
        "mode": input.settings.mode,
        "notifications": input.settings.notifications,
        "default_profile": input.settings.default_profile,
        "startup": input.settings.startup,
        "update_channel": input.settings.update_channel,
        "extra_path": extra_path,
        "env_override_keys": env_keys,
        "path_sources": path_sources,
    });
    let doctor = input.doctor.map(|doctor| {
        let probes: Vec<Value> = doctor
            .probes
            .iter()
            .map(|probe| {
                json!({
                    "id": probe.id,
                    "found": probe.found.is_some(),
                    "version": probe.found.as_ref().map(|found| scrub(&found.version)),
                    "path": probe.found.as_ref().map(|found| scrub(&found.path)),
                    "required_for": probe.required_for,
                    "note": probe.note.as_deref().map(scrub),
                })
            })
            .collect();
        let targets: Vec<Value> = doctor
            .targets
            .iter()
            .map(|target| {
                json!({
                    "id": target.id,
                    "ready": target.ready,
                    "missing": target.missing,
                })
            })
            .collect();
        json!({
            "summary": doctor.summary,
            "probes": probes,
            "targets": targets,
        })
    });
    let log_entries: Vec<LogEntry> = input
        .entries
        .iter()
        .cloned()
        .map(|entry| sanitize_entry(entry, input.root))
        .collect();
    let start = input.disk_lines.len().saturating_sub(DISK_TAIL_LINES);
    let recent_log_lines: Vec<String> = input.disk_lines[start..]
        .iter()
        .map(|line| scrub(line))
        .collect();
    let bundle = json!({
        "schema": "polypack-diagnostics/v1",
        "generated_at": now_ms(),
        "app": app,
        "cli": cli,
        "settings": settings,
        "doctor": doctor,
        "log_entries": log_entries,
        "recent_log_lines": recent_log_lines,
    });
    serde_json::to_string_pretty(&bundle).unwrap_or_else(|_| bundle.to_string())
}
