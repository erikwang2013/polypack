//! `polypack` sidecar 进程封装：定位二进制、`--json` 一次性执行、流式构建与取消。
//!
//! 契约见 `apps/shared/sidecar-protocol.md` §1：参数数组、stdout 纯 JSONL、stderr 尾部 64 KiB、
//! 独立进程组取消（SIGTERM → 宽限 → SIGKILL）。

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use crate::applog;
use crate::cancel;

pub use crate::build_state::*;
pub use crate::cancel::{CancelHandle, CancelRegistry};

/// stderr 保留的尾部字节数。
pub const STDERR_TAIL_LIMIT: usize = 64 * 1024;
/// 一次性任务 stdout / stderr 各自最大捕获字节数。
pub const ONESHOT_CAPTURE_LIMIT: usize = 16 * 1024 * 1024;
const READER_JOIN_TIMEOUT: Duration = Duration::from_millis(500);

/// sidecar 子进程从当前进程继承的最小环境变量基线（契约 §1.3）。
pub const ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "TMPDIR",
    "TEMP",
    "TMP",
    "LANG",
    "LC_ALL",
    "LC_MESSAGES",
    "LC_CTYPE",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "USERPROFILE",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "APPDATA",
    "LOCALAPPDATA",
    "HOMEDRIVE",
    "HOMEPATH",
];

/// 已定位的 `polypack` CLI。
#[derive(Debug, Clone)]
pub struct Sidecar {
    path: PathBuf,
}

/// `run_json` 结果：解析出的 JSON 事件、stderr 原文、退出状态。
#[derive(Debug, Clone)]
pub struct SidecarOutput {
    pub events: Vec<Value>,
    pub stderr: String,
    pub success: bool,
    pub code: Option<i32>,
    /// stdout 或 stderr 超过捕获上限被截断。
    pub truncated: bool,
}

/// 流式任务结束后的收敛信息。
#[derive(Debug, Clone)]
pub struct StreamOutcome {
    pub success: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub cancelled: bool,
}

#[cfg(debug_assertions)]
fn dev_fallback_candidate() -> Option<PathBuf> {
    Some(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/debug/polypack"
    )))
}

#[cfg(not(debug_assertions))]
fn dev_fallback_candidate() -> Option<PathBuf> {
    None
}

/// 候选可执行文件顺序：打包路径优先，最后才是仓库内开发构建（仅 debug 构建）。
fn locate_candidates(appdir: Option<&Path>, exe: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(appdir) = appdir.filter(|path| !path.as_os_str().is_empty()) {
        candidates.push(appdir.join("usr/lib/polypack/polypack"));
    }
    candidates.push(PathBuf::from("/usr/lib/polypack/polypack"));
    if let Some(parent) = exe.and_then(Path::parent) {
        candidates.push(parent.join("../lib/polypack/polypack"));
    }
    candidates.push(PathBuf::from("/opt/polypack/bin/polypack"));
    if let Some(dev) = dev_fallback_candidate() {
        candidates.push(dev);
    }
    candidates
}

fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|path| path.is_file()).cloned()
}

impl Sidecar {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// 定位方式：`POLYPACK_BIN` → 打包内置路径（AppImage / usr / opt）→ 编译期仓库内开发构建。
    pub fn locate() -> Result<Self, String> {
        if let Some(raw) = std::env::var_os("POLYPACK_BIN")
            && !raw.is_empty()
        {
            let path = PathBuf::from(raw);
            if path.is_file() {
                return Ok(Self::new(path));
            }
            return Err(format!(
                "环境变量 POLYPACK_BIN 指向的 polypack 不存在或不是文件：{}",
                path.display()
            ));
        }
        let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
        let exe = std::env::current_exe().ok();
        let candidates = locate_candidates(appdir.as_deref(), exe.as_deref());
        if let Some(path) = first_existing(&candidates) {
            return Ok(Self::new(path));
        }
        #[cfg(debug_assertions)]
        let dev_hint = format!(
            "，或先在仓库根执行 `cargo build -p polypack-cli --bin polypack` 生成 {}",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/debug/polypack")
        );
        #[cfg(not(debug_assertions))]
        let dev_hint = String::new();
        Err(format!(
            "未找到 polypack CLI。请设置环境变量 POLYPACK_BIN 指向二进制{dev_hint}"
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 运行一次性命令并解析 stdout JSONL；独立进程组、有界捕获、全局登记表可取消。
    pub fn run_json(
        &self,
        args: &[String],
        cwd: Option<&Path>,
        extra_env: &BTreeMap<String, String>,
        extra_path: &[String],
    ) -> Result<SidecarOutput, String> {
        let mut command = self.command(args, cwd, extra_env, extra_path)?;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                let message = format!("无法启动 polypack（{}）：{err}", self.path.display());
                applog::record_sidecar(args, cwd, None, "", &format!("spawn failed: {message}"));
                return Err(message);
            }
        };
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法读取 polypack stdout".to_string())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "无法读取 polypack stderr".to_string())?;
        let pid = child.id() as libc::pid_t;
        let cancel = CancelHandle::new(pid);
        cancel::register_oneshot(cancel::task_label(args), cancel.clone());
        let stdout_buf = Arc::new(Mutex::new(CappedBytes::default()));
        let stderr_buf = Arc::new(Mutex::new(CappedBytes::default()));
        let (stdout_done_tx, stdout_done_rx) = mpsc::channel();
        let out_writer = stdout_buf.clone();
        let stdout_thread = std::thread::spawn(move || {
            read_capped(stdout, ONESHOT_CAPTURE_LIMIT, &out_writer);
            let _ = stdout_done_tx.send(());
        });
        let (stderr_done_tx, stderr_done_rx) = mpsc::channel();
        let err_writer = stderr_buf.clone();
        let stderr_thread = std::thread::spawn(move || {
            read_capped(stderr, ONESHOT_CAPTURE_LIMIT, &err_writer);
            let _ = stderr_done_tx.send(());
        });
        let status = child.wait();
        kill_process_group(pid);
        cancel.mark_finished();
        join_bounded(stdout_done_rx, stdout_thread);
        join_bounded(stderr_done_rx, stderr_thread);
        cancel::release_oneshot(&cancel);
        let (stdout_bytes, stdout_truncated) = stdout_buf
            .lock()
            .map(|buf| (buf.bytes.clone(), buf.truncated))
            .unwrap_or_default();
        let (stderr_bytes, stderr_truncated) = stderr_buf
            .lock()
            .map(|buf| (buf.bytes.clone(), buf.truncated))
            .unwrap_or_default();
        let stdout = String::from_utf8_lossy(&stdout_bytes);
        let events: Vec<Value> = stdout
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
            .collect();
        let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();
        let (success, code) = match &status {
            Ok(status) => (status.success(), status.code()),
            Err(_) => (false, None),
        };
        let message = if cancel.is_cancelled() {
            "cancelled"
        } else if success {
            "ok"
        } else {
            "failed"
        };
        applog::record_sidecar(args, cwd, code, &stderr, message);
        Ok(SidecarOutput {
            events,
            stderr,
            success,
            code,
            truncated: stdout_truncated || stderr_truncated,
        })
    }

    /// 运行 `polypack --version`，返回原始版本行（如 `polypack 2.0.2`）。
    pub fn version(&self) -> Result<String, String> {
        let mut command = Command::new(&self.path);
        command.arg("--version");
        apply_baseline_env(&mut command);
        let output = command
            .output()
            .map_err(|err| format!("无法启动 polypack（{}）：{err}", self.path.display()))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("polypack --version 失败：{}", stderr.trim()));
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() {
            return Err("polypack --version 没有输出".to_string());
        }
        Ok(text)
    }

    /// 启动流式构建：stdout 在读取线程逐行解析 JSON 并经 channel 送出（不等到进程结束）。
    /// 接收端关闭后仍继续排空管道，避免子进程写阻塞。
    pub fn spawn_stream(
        &self,
        args: &[String],
        cwd: Option<&Path>,
        extra_env: &BTreeMap<String, String>,
        extra_path: &[String],
    ) -> Result<(SidecarProcess, Receiver<Value>), String> {
        let mut command = self.command(args, cwd, extra_env, extra_path)?;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                let message = format!("无法启动 polypack（{}）：{err}", self.path.display());
                applog::record_sidecar(args, cwd, None, "", &format!("spawn failed: {message}"));
                return Err(message);
            }
        };
        applog::record_sidecar(args, cwd, None, "", "stream started");
        let pid = child.id() as libc::pid_t;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法读取 polypack stdout".to_string())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "无法读取 polypack stderr".to_string())?;
        let (tx, rx) = mpsc::channel();
        let (stdout_done_tx, stdout_done_rx) = mpsc::channel();
        let stdout_thread = std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
                    let _ = tx.send(value);
                }
            }
            let _ = stdout_done_tx.send(());
        });
        let stderr_tail = Arc::new(Mutex::new(Vec::new()));
        let (stderr_done_tx, stderr_done_rx) = mpsc::channel();
        let tail_writer = stderr_tail.clone();
        let stderr_thread = std::thread::spawn(move || {
            read_tail_into(stderr, STDERR_TAIL_LIMIT, &tail_writer);
            let _ = stderr_done_tx.send(());
        });
        let cancel = CancelHandle::new(pid);
        let process = SidecarProcess {
            child,
            cancel,
            args: args.to_vec(),
            cwd: cwd.map(Path::to_path_buf),
            stdout_thread: Some(stdout_thread),
            stderr_thread: Some(stderr_thread),
            stdout_done: Some(stdout_done_rx),
            stderr_done: Some(stderr_done_rx),
            stderr_tail,
        };
        Ok((process, rx))
    }

    fn command(
        &self,
        args: &[String],
        cwd: Option<&Path>,
        extra_env: &BTreeMap<String, String>,
        extra_path: &[String],
    ) -> Result<Command, String> {
        let mut command = Command::new(&self.path);
        command.args(args).arg("--json");
        apply_baseline_env(&mut command);
        if let Some(dir) = cwd {
            if !dir.is_dir() {
                return Err(format!("工作目录不存在或不是目录：{}", dir.display()));
            }
            command.current_dir(dir);
        }
        apply_extra_path(&mut command, extra_path);
        let home = std::env::var("HOME").ok();
        for (key, value) in extra_env {
            if key.trim().is_empty() {
                continue;
            }
            if crate::settings::is_tool_path_key(key) {
                command.env(key, crate::settings::expand_tilde(value, home.as_deref()));
            } else {
                command.env(key, value);
            }
        }
        Ok(command)
    }
}

fn apply_baseline_env(command: &mut Command) {
    command.env_clear();
    for key in ENV_ALLOWLIST {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
}

fn apply_extra_path(command: &mut Command, extra_path: &[String]) {
    let home = std::env::var("HOME").ok();
    let extra: Vec<String> = extra_path
        .iter()
        .map(|dir| dir.trim())
        .filter(|dir| !dir.is_empty())
        .map(|dir| crate::settings::expand_tilde(dir, home.as_deref()))
        .collect();
    if extra.is_empty() {
        return;
    }
    let base = std::env::var_os("PATH").unwrap_or_default();
    let mut parts: Vec<PathBuf> = extra.iter().map(PathBuf::from).collect();
    parts.extend(std::env::split_paths(&base));
    let joined = std::env::join_paths(parts)
        .unwrap_or_else(|_| OsString::from(extra.join(std::path::MAIN_SEPARATOR_STR)));
    command.env("PATH", joined);
}

mod process;

pub use process::SidecarProcess;
use process::{CappedBytes, join_bounded, kill_process_group, read_capped, read_tail_into};

#[cfg(test)]
mod tests;
