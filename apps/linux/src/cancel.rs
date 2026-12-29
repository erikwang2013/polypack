//! sidecar 取消句柄与活动任务登记表：进程组 SIGTERM → 宽限 → SIGKILL。

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CANCEL_GRACE: Duration = Duration::from_millis(500);

/// 可克隆的取消句柄：对进程组先 SIGTERM，500 ms 后未结束再 SIGKILL。
#[derive(Clone)]
pub struct CancelHandle {
    pub(crate) pid: libc::pid_t,
    cancelled: Arc<AtomicBool>,
    pub(crate) finished: Arc<AtomicBool>,
}

impl CancelHandle {
    pub(crate) fn new(pid: libc::pid_t) -> Self {
        Self {
            pid,
            cancelled: Arc::new(AtomicBool::new(false)),
            finished: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        // 始终记录取消意图（即使子进程已退出但 UI 尚未消费结果）；仅对未收敛进程发信号。
        let already = self.cancelled.swap(true, Ordering::SeqCst);
        if already || self.finished.load(Ordering::SeqCst) {
            return;
        }
        // 负 pid = 整个进程组（cargo / npm / apksigner 等孙进程一并终止）。
        unsafe {
            libc::kill(-self.pid, libc::SIGTERM);
        }
        let finished = self.finished.clone();
        let pid = self.pid;
        std::thread::spawn(move || {
            std::thread::sleep(CANCEL_GRACE);
            if !finished.load(Ordering::SeqCst) {
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
            }
        });
    }

    /// 进程组是否仍有存活进程（用于退出时短暂等待）；EPERM 也视为存活，仅 ESRCH 视为结束。
    pub fn is_alive(&self) -> bool {
        if self.finished.load(Ordering::SeqCst) {
            return false;
        }
        if unsafe { libc::kill(-self.pid, 0) } == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    /// 子进程已退出且进程组残留成员已清理：此后 cancel 不再发信号（避免 PID 复用误杀）。
    pub(crate) fn mark_finished(&self) {
        self.finished.store(true, Ordering::SeqCst);
    }

    fn same(&self, other: &Self) -> bool {
        self.pid == other.pid && Arc::ptr_eq(&self.cancelled, &other.cancelled)
    }
}

#[derive(Clone)]
struct TaskEntry {
    label: String,
    handle: CancelHandle,
}

/// 从 sidecar argv 推导任务坞标签：`polypack <子命令>`，双段命令保留第二段（如 `farm worker`）。
pub fn task_label(args: &[String]) -> String {
    let Some(index) = args
        .iter()
        .position(|arg| !arg.starts_with('-') && !arg.trim().is_empty())
    else {
        return "polypack".to_string();
    };
    let sub = args[index].as_str();
    let second = matches!(sub, "farm" | "plugin" | "bridge")
        .then(|| {
            args[index + 1..]
                .iter()
                .find(|arg| !arg.starts_with('-') && !arg.trim().is_empty())
        })
        .flatten();
    match second {
        Some(second) => format!("polypack {sub} {second}"),
        None => format!("polypack {sub}"),
    }
}

/// 应用级活动 sidecar 登记表：流开始时带标签登记，窗口关闭 / 应用退出时统一取消。
#[derive(Clone, Default)]
pub struct CancelRegistry {
    entries: Rc<RefCell<Vec<TaskEntry>>>,
}

impl CancelRegistry {
    /// 不带标签登记（默认标签 `sidecar`，供非流式调用使用）。
    pub fn register(&self, handle: CancelHandle) {
        self.register_labeled("sidecar", handle);
    }

    /// 带显示标签登记活动任务。
    pub fn register_labeled(&self, label: impl Into<String>, handle: CancelHandle) {
        self.entries.borrow_mut().push(TaskEntry {
            label: label.into(),
            handle,
        });
    }

    /// 活动任务快照（标签 + 句柄），供任务坞展示与逐个停止。
    pub fn snapshot(&self) -> Vec<(String, CancelHandle)> {
        self.entries
            .borrow()
            .iter()
            .map(|entry| (entry.label.clone(), entry.handle.clone()))
            .collect()
    }

    pub fn release(&self, handle: &CancelHandle) {
        self.entries
            .borrow_mut()
            .retain(|entry| !entry.handle.same(handle));
    }

    pub fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    fn handles(&self) -> Vec<CancelHandle> {
        self.entries
            .borrow()
            .iter()
            .map(|entry| entry.handle.clone())
            .collect()
    }

    pub fn cancel_all(&self) {
        for handle in self.handles() {
            handle.cancel();
        }
    }

    /// 取消全部并最多等待 `timeout` 让进程组退出（不阻塞更久）。
    pub fn cancel_all_and_wait(&self, timeout: Duration) {
        cancel_handles_and_wait(self.handles(), timeout);
    }
}

fn cancel_handles_and_wait(handles: Vec<CancelHandle>, timeout: Duration) {
    if handles.is_empty() {
        return;
    }
    for handle in &handles {
        handle.cancel();
    }
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline && handles.iter().any(CancelHandle::is_alive) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// 全局一次性任务（run_json / 非流式调用）登记表：跨线程安全。
static ONESHOT_ENTRIES: OnceLock<Mutex<Vec<TaskEntry>>> = OnceLock::new();

fn oneshot_entries() -> &'static Mutex<Vec<TaskEntry>> {
    ONESHOT_ENTRIES.get_or_init(|| Mutex::new(Vec::new()))
}

fn oneshot_handles() -> Vec<CancelHandle> {
    oneshot_entries()
        .lock()
        .map(|entries| entries.iter().map(|entry| entry.handle.clone()).collect())
        .unwrap_or_default()
}

/// 登记一个一次性任务。
pub fn register_oneshot(label: impl Into<String>, handle: CancelHandle) {
    if let Ok(mut entries) = oneshot_entries().lock() {
        entries.push(TaskEntry {
            label: label.into(),
            handle,
        });
    }
}

/// 释放一次性任务登记（完成或取消后调用）。
pub fn release_oneshot(handle: &CancelHandle) {
    if let Ok(mut entries) = oneshot_entries().lock() {
        entries.retain(|entry| !entry.handle.same(handle));
    }
}

pub fn oneshot_snapshot() -> Vec<(String, CancelHandle)> {
    oneshot_entries()
        .lock()
        .map(|entries| {
            entries
                .iter()
                .map(|entry| (entry.label.clone(), entry.handle.clone()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn oneshot_is_empty() -> bool {
    oneshot_entries()
        .lock()
        .map(|entries| entries.is_empty())
        .unwrap_or(true)
}

pub fn cancel_all_oneshots() {
    for handle in oneshot_handles() {
        handle.cancel();
    }
}

/// 取消 UI 登记任务与全局一次性任务，并在同一 deadline 内等待进程组退出。
pub fn cancel_all_and_wait(registry: &CancelRegistry, timeout: Duration) {
    let mut handles = registry.handles();
    handles.extend(oneshot_handles());
    cancel_handles_and_wait(handles, timeout);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 不存在的进程组 pid：取消只置位意图，不触碰真实进程。
    fn fake_handle() -> CancelHandle {
        CancelHandle::new(2_000_000_000)
    }

    #[test]
    fn task_label_derives_subcommand_and_two_word_commands() {
        let args = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            task_label(&args(&["build", "--config", "x"])),
            "polypack build"
        );
        assert_eq!(
            task_label(&args(&["verify", "--config", "x"])),
            "polypack verify"
        );
        assert_eq!(
            task_label(&args(&["publish", "--config", "x"])),
            "polypack publish"
        );
        assert_eq!(
            task_label(&args(&["release", "--config", "x"])),
            "polypack release"
        );
        assert_eq!(
            task_label(&args(&["deploy", "line-liff"])),
            "polypack deploy"
        );
        assert_eq!(
            task_label(&args(&["retry", "--from", "sign"])),
            "polypack retry"
        );
        assert_eq!(
            task_label(&args(&["farm", "worker", "--dir", "d"])),
            "polypack farm worker"
        );
        assert_eq!(
            task_label(&args(&["farm", "submit", "--dir", "d"])),
            "polypack farm submit"
        );
        assert_eq!(
            task_label(&args(&["plugin", "add", "spec"])),
            "polypack plugin add"
        );
        assert_eq!(
            task_label(&args(&["bridge", "generate", "--config", "c"])),
            "polypack bridge generate"
        );
        assert_eq!(task_label(&args(&["dev", "--config", "c"])), "polypack dev");
        assert_eq!(task_label(&args(&[])), "polypack");
        assert_eq!(task_label(&args(&["--json"])), "polypack");
        assert_eq!(
            task_label(&args(&["farm", "--json", "worker"])),
            "polypack farm worker"
        );
    }

    #[test]
    fn registry_snapshot_release_and_cancel_all_with_labels() {
        let registry = CancelRegistry::default();
        assert!(registry.is_empty());
        let first = fake_handle();
        let second = fake_handle();
        registry.register(first.clone());
        registry.register_labeled("polypack build", second.clone());
        let snapshot = registry.snapshot();
        assert_eq!(snapshot.len(), 2);
        assert_eq!(snapshot[0].0, "sidecar");
        assert_eq!(snapshot[1].0, "polypack build");

        registry.release(&first);
        let snapshot = registry.snapshot();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].0, "polypack build");
        assert!(!first.is_cancelled());

        registry.cancel_all();
        assert!(second.is_cancelled());
        assert!(!registry.is_empty(), "cancel_all 只发取消，不负责释放");

        registry.release(&second);
        assert!(registry.is_empty());
    }
}
