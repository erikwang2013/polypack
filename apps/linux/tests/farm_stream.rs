//! 农场 worker 流式生命周期测试：用临时 shell 脚本冒充 `polypack farm worker`（不依赖 GTK）。

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use polypack_gui_gtk::farm::finish_worker_events;
use polypack_gui_gtk::sidecar::{CancelRegistry, Sidecar};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-farm-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("临时目录可创建");
        Self { path }
    }

    fn script(&self, body: &str) -> Sidecar {
        let path = self.path.join("fake-polypack");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("写脚本");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        Sidecar::new(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn retry<T>(mut run: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    for _ in 0..20 {
        match run() {
            Err(err) if err.contains("Text file busy") => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
    run()
}

#[test]
fn worker_stream_normal_exit_yields_parsed_status() {
    let dir = TempDir::new("worker-exit");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"warning","stage":"farm","message":"worker w1 已注册（x86_64-unknown-linux-gnu，宿主 Linux，可构建 1 个目标，本次最多接 2 个任务）"}'
printf '%s\n' '{"event":"warning","stage":"farm","message":"任务 job-1 完成：1 个产物（缓存命中 0/1）"}'
printf '%s\n' '{"event":"failed","stage":"farm/job-2","code":"E_BUILD_0001","message":"编译失败"}'
exit 0"#,
    );
    let args = vec!["farm".to_string(), "worker".to_string()];
    let (process, rx) =
        retry(|| sidecar.spawn_stream(&args, Some(&dir.path), &BTreeMap::new(), &[]))
            .expect("可启动");
    let outcome = process.wait();
    let events: Vec<_> = rx.try_iter().collect();
    let finished = finish_worker_events(outcome, &events);
    assert!(finished.ok(), "退出码 0 = 正常停止");
    assert!(finished.status.registered);
    assert_eq!(finished.status.worker_id.as_deref(), Some("w1"));
    assert_eq!(finished.status.completed_jobs, 1);
    assert_eq!(finished.status.failed_jobs, 1);
}

#[test]
fn worker_stream_stop_cancels_through_registry_and_records_cancel() {
    let dir = TempDir::new("worker-stop");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"warning","stage":"farm","message":"worker w2 已注册（aarch64-apple-darwin，宿主 MacOs，可构建 0 个目标，本次最多接 不限 个任务）"}'
sleep 30
printf '%s\n' '{"event":"warning","stage":"farm","message":"任务 late 完成：0 个产物（缓存命中 0/0）"}'
exit 0"#,
    );
    let args = vec!["farm".to_string(), "worker".to_string()];
    let (process, rx) =
        retry(|| sidecar.spawn_stream(&args, Some(&dir.path), &BTreeMap::new(), &[]))
            .expect("可启动");
    let first = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("注册告警应流式到达");
    assert_eq!(first["event"], "warning");
    let handle = process.cancel_handle();
    let registry = CancelRegistry::default();
    registry.register(handle.clone());
    let (tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(process.wait());
    });
    let started = Instant::now();
    registry.cancel_all_and_wait(Duration::from_secs(2));
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("取消后 worker 应退出");
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(outcome.cancelled);
    assert!(!outcome.success);
    registry.release(&handle);
    assert!(registry.is_empty());
    let mut events = vec![first];
    events.extend(rx.try_iter());
    let finished = finish_worker_events(outcome, &events);
    assert!(finished.cancelled);
    assert!(!finished.ok());
    assert!(finished.failure.is_none(), "用户停止不算失败");
    assert!(finished.status.registered);
    assert_eq!(finished.status.worker_id.as_deref(), Some("w2"));
    assert!(
        events
            .iter()
            .all(|value| value["message"].as_str()
                != Some("任务 late 完成：0 个产物（缓存命中 0/0）")),
        "被终止后不应再收到后续日志：{events:?}"
    );
}
