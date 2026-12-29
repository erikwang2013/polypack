//! 流式 sidecar 进程句柄：等待、清理进程组残留成员、读取线程有界 join 与有界捕获。

use std::io::Read;
use std::path::PathBuf;
use std::process::Child;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use super::{CancelHandle, READER_JOIN_TIMEOUT, StreamOutcome, applog};
/// 清理子进程退出后仍留在本进程组内的孙进程（仅用于我们以 process_group(0) 启动的子进程）。
pub(super) fn kill_process_group(pid: libc::pid_t) {
    unsafe {
        libc::kill(-pid, libc::SIGKILL);
    }
}

/// 有界 join 读取线程：超时后分离，避免孙进程持有管道阻塞 UI。
pub(super) fn join_bounded(done: Receiver<()>, handle: JoinHandle<()>) {
    if done.recv_timeout(READER_JOIN_TIMEOUT).is_ok() {
        let _ = handle.join();
    } else {
        drop(handle);
    }
}

/// 正在流式运行的 sidecar 进程。
pub struct SidecarProcess {
    pub(super) child: Child,
    pub(super) cancel: CancelHandle,
    pub(super) args: Vec<String>,
    pub(super) cwd: Option<PathBuf>,
    pub(super) stdout_thread: Option<JoinHandle<()>>,
    pub(super) stderr_thread: Option<JoinHandle<()>>,
    pub(super) stdout_done: Option<Receiver<()>>,
    pub(super) stderr_done: Option<Receiver<()>>,
    pub(super) stderr_tail: Arc<Mutex<Vec<u8>>>,
}

impl SidecarProcess {
    pub fn pid(&self) -> i32 {
        self.cancel.pid
    }

    pub fn cancel_handle(&self) -> CancelHandle {
        self.cancel.clone()
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// 等待子进程退出并收集 stderr；取消后 `success` 恒为 false。
    /// 子进程退出后先 SIGKILL 进程组残留成员并置 finished，再有界 join 读取线程。
    pub fn wait(mut self) -> StreamOutcome {
        let status = self.child.wait();
        kill_process_group(self.cancel.pid);
        self.cancel.mark_finished();
        let deadline = Instant::now() + READER_JOIN_TIMEOUT;
        let stdout_done = self
            .stdout_done
            .take()
            .is_some_and(|rx| rx.recv_timeout(READER_JOIN_TIMEOUT).is_ok());
        if stdout_done && let Some(handle) = self.stdout_thread.take() {
            let _ = handle.join();
        } else {
            drop(self.stdout_thread.take());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        let stderr_done = self
            .stderr_done
            .take()
            .is_some_and(|rx| rx.recv_timeout(remaining).is_ok());
        if stderr_done && let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        } else {
            drop(self.stderr_thread.take());
        }
        let cancelled = self.cancel.is_cancelled();
        let stderr = self
            .stderr_tail
            .lock()
            .map(|buffer| String::from_utf8_lossy(&buffer).into_owned())
            .unwrap_or_default();
        let (success, code) = match status {
            Ok(status) => (status.success(), status.code()),
            Err(_) => (false, None),
        };
        let message = if cancelled {
            "cancelled"
        } else if success {
            "ok"
        } else {
            "failed"
        };
        applog::record_sidecar(&self.args, self.cwd.as_deref(), code, &stderr, message);
        StreamOutcome {
            success: !cancelled && success,
            code,
            stderr,
            cancelled,
        }
    }
}

impl Drop for SidecarProcess {
    fn drop(&mut self) {
        if self.stdout_thread.is_some()
            || self.stderr_thread.is_some()
            || self.stdout_done.is_some()
            || self.stderr_done.is_some()
        {
            self.cancel.cancel();
            let _ = self.child.wait();
            kill_process_group(self.cancel.pid);
            self.cancel.mark_finished();
            applog::record_sidecar(
                &self.args,
                self.cwd.as_deref(),
                None,
                "",
                "cancelled (dropped)",
            );
        }
    }
}

/// 有界捕获缓冲：前 `limit` 字节保留，超出部分丢弃并标记截断。
#[derive(Default)]
pub(super) struct CappedBytes {
    pub(super) bytes: Vec<u8>,
    pub(super) truncated: bool,
}

pub(super) fn read_capped<R: Read>(mut reader: R, limit: usize, out: &Mutex<CappedBytes>) {
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                if let Ok(mut buffer) = out.lock() {
                    let remaining = limit.saturating_sub(buffer.bytes.len());
                    let take = remaining.min(read);
                    buffer.bytes.extend_from_slice(&chunk[..take]);
                    if take < read {
                        buffer.truncated = true;
                    }
                }
            }
        }
    }
}

/// 读取流并仅保留最后 `limit` 字节（UTF-8 有损解码），持续写入共享尾部缓冲。
pub(super) fn read_tail_into<R: Read>(mut reader: R, limit: usize, out: &Mutex<Vec<u8>>) {
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                if let Ok(mut buffer) = out.lock() {
                    buffer.extend_from_slice(&chunk[..read]);
                    if buffer.len() > limit {
                        let excess = buffer.len() - limit;
                        buffer.drain(..excess);
                    }
                }
            }
        }
    }
}
