//! 流式运行封装测试：用临时脚本冒充 sidecar，验证事件轮询、完成回调与取消（不依赖显示服务器）。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use libadwaita as adw;
use polypack_gui_gtk::sidecar::{CancelRegistry, Sidecar, StreamOutcome};
use polypack_gui_gtk::ui::stream::{StreamSpec, start_stream};

static COUNTER: AtomicUsize = AtomicUsize::new(0);
/// glib 默认主上下文只能被一个线程占有；串行运行本文件的测试。
static GLIB_LOCK: Mutex<()> = Mutex::new(());

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-stream-{tag}-{}-{}",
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
fn stream_runner_delivers_events_and_success_outcome() {
    let _guard = GLIB_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let dir = TempDir::new("ok");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"verified","target":"linux","checker":"signature","ok":true}'
exit 0"#,
    );
    let cancels = CancelRegistry::default();
    let args = vec!["verify".to_string()];
    let env = BTreeMap::new();
    let events = Rc::new(RefCell::new(Vec::new()));
    let outcome = Rc::new(RefCell::new(None::<StreamOutcome>));
    let main_loop = adw::glib::MainLoop::new(None, false);
    let timeout = {
        let guard = main_loop.clone();
        adw::glib::timeout_add_seconds_local(10, move || {
            guard.quit();
            adw::glib::ControlFlow::Break
        })
    };
    let events_cb = events.clone();
    let outcome_cb = outcome.clone();
    let quit = main_loop.clone();
    let handle = retry(|| {
        let args = args.clone();
        let cwd = dir.path.clone();
        let env = env.clone();
        let events_cb = events_cb.clone();
        let outcome_cb = outcome_cb.clone();
        let quit = quit.clone();
        start_stream(
            &cancels,
            &sidecar,
            StreamSpec {
                args: &args,
                cwd: Some(&cwd),
                env: &env,
                extra_path: &[],
            },
            move |value| events_cb.borrow_mut().push(value),
            move |stream| {
                *outcome_cb.borrow_mut() = Some(stream);
                quit.quit();
            },
        )
    })
    .expect("应启动流");
    main_loop.run();
    timeout.remove();

    let events = events.borrow();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event"], "verified");
    assert_eq!(events[0]["target"], "linux");
    let outcome = outcome.borrow().clone().expect("应收到完成回调");
    assert!(outcome.success);
    assert!(!outcome.cancelled);
    assert_eq!(outcome.code, Some(0));
    assert!(cancels.is_empty(), "完成后应释放取消句柄");
    drop(handle);
}

#[test]
fn stream_runner_cancel_sets_cancelled_and_releases_handle() {
    let _guard = GLIB_LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let dir = TempDir::new("cancel");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"verified","target":"linux","checker":"signature","ok":true}'
sleep 30
exit 0"#,
    );
    let cancels = CancelRegistry::default();
    let args = vec!["verify".to_string()];
    let env = BTreeMap::new();
    let handle_slot: Rc<RefCell<Option<polypack_gui_gtk::sidecar::CancelHandle>>> =
        Rc::new(RefCell::new(None));
    let outcome = Rc::new(RefCell::new(None::<StreamOutcome>));
    let main_loop = adw::glib::MainLoop::new(None, false);
    let timeout = {
        let guard = main_loop.clone();
        adw::glib::timeout_add_seconds_local(10, move || {
            guard.quit();
            adw::glib::ControlFlow::Break
        })
    };
    let cancel_cb = handle_slot.clone();
    let outcome_cb = outcome.clone();
    let quit = main_loop.clone();
    let started = Instant::now();
    let handle = retry(|| {
        let args = args.clone();
        let cwd = dir.path.clone();
        let env = env.clone();
        let cancel_cb = cancel_cb.clone();
        let outcome_cb = outcome_cb.clone();
        let quit = quit.clone();
        start_stream(
            &cancels,
            &sidecar,
            StreamSpec {
                args: &args,
                cwd: Some(&cwd),
                env: &env,
                extra_path: &[],
            },
            move |value| {
                if value["event"] == "verified"
                    && let Some(handle) = cancel_cb.borrow().clone()
                {
                    handle.cancel();
                }
            },
            move |stream| {
                *outcome_cb.borrow_mut() = Some(stream);
                quit.quit();
            },
        )
    })
    .expect("应启动流");
    *handle_slot.borrow_mut() = Some(handle.clone());
    main_loop.run();
    timeout.remove();

    let outcome = outcome.borrow().clone().expect("应收到完成回调");
    assert!(outcome.cancelled);
    assert!(!outcome.success);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "取消后应尽快结束，实际 {:?}",
        started.elapsed()
    );
    assert!(cancels.is_empty(), "取消后应释放取消句柄");
    drop(handle);
}
