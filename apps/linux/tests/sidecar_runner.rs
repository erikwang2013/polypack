//! sidecar 运行器测试：用临时 shell 脚本冒充 `polypack`，不依赖真实 CLI / 显示服务器。

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use polypack_gui_gtk::sidecar::{CancelRegistry, Sidecar};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// 全局 oneshot 登记表是进程级状态：会断言其内容的测试串行执行。
static ONESHOT_LOCK: Mutex<()> = Mutex::new(());

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-sidecar-{tag}-{}-{}",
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

/// 并发测试里另一线程 fork 可能短暂继承脚本写 fd 导致 ETXTBSY；重试几次即可。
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

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn run_json_appends_json_flag_and_parses_events() {
    let _guard = ONESHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("run-json");
    let sidecar = dir.script(
        r#"printf '{"args":"%s"}\n' "$*"
printf '%s\n' 'not-json' '{"event":"two","n":2}'
echo 'oops' >&2
exit 3"#,
    );
    let args = vec![
        "doctor".to_string(),
        "--config".to_string(),
        "x".to_string(),
    ];
    let output =
        retry(|| sidecar.run_json(&args, Some(&dir.path), &BTreeMap::new(), &[])).expect("可运行");
    assert_eq!(output.events.len(), 2, "非 JSON 行应被忽略");
    assert_eq!(output.events[0]["args"], "doctor --config x --json");
    assert_eq!(output.events[1]["n"], 2);
    assert!(output.stderr.contains("oops"));
    assert!(!output.success);
    assert_eq!(output.code, Some(3));
}

#[test]
fn extra_path_and_env_apply_to_child_only() {
    let _guard = ONESHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("env");
    let sidecar = dir.script(r#"printf '{"path":"%s","foo":"%s"}\n' "$PATH" "$FOO""#);
    let env = BTreeMap::from([("FOO".to_string(), "bar".to_string())]);
    let output = retry(|| {
        sidecar.run_json(
            &["targets".to_string()],
            Some(&dir.path),
            &env,
            &["/opt/extra/bin".to_string(), " ".to_string()],
        )
    })
    .expect("可运行");
    let event = &output.events[0];
    let path = event["path"].as_str().unwrap();
    assert!(path.starts_with("/opt/extra/bin:"), "PATH={path}");
    assert_eq!(event["foo"], "bar");
    assert!(std::env::var("FOO").is_err(), "覆盖只进子进程");
    assert!(
        !std::env::var("PATH")
            .unwrap()
            .starts_with("/opt/extra/bin:")
    );
}

#[test]
fn version_runs_without_json_flag() {
    let _guard = ONESHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("version");
    let sidecar = dir.script(
        r#"if [ "$1" = "--version" ]; then echo 'polypack 2.0.2'; exit 0; fi
echo 'unexpected args' >&2; exit 1"#,
    );
    assert_eq!(retry(|| sidecar.version()).unwrap(), "polypack 2.0.2");
}

#[test]
fn spawn_stream_streams_then_cancels_whole_tree() {
    let dir = TempDir::new("cancel");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"planned","targets":["linux"],"excluded":[]}'
sleep 30
printf '%s\n' '{"event":"never"}
exit 0"#,
    );
    let (process, rx) = retry(|| {
        sidecar.spawn_stream(
            &["build".to_string()],
            Some(&dir.path),
            &BTreeMap::new(),
            &[],
        )
    })
    .expect("可启动");
    let first = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("首个事件应流式到达");
    assert_eq!(first["event"], "planned");
    let started = Instant::now();
    process.cancel();
    let outcome = process.wait();
    assert!(outcome.cancelled);
    assert!(!outcome.success);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "取消应在宽限内结束，实际 {:?}",
        started.elapsed()
    );
    let rest: Vec<_> = rx.try_iter().collect();
    assert!(
        rest.iter().all(|value| value["event"] != "never"),
        "被终止后不应再收到后续事件：{rest:?}"
    );
}

#[test]
fn natural_exit_reports_success_and_tail_limited_stderr() {
    let dir = TempDir::new("tail");
    let sidecar = dir.script(
        r#"dd if=/dev/zero bs=1024 count=80 2>/dev/null | tr '\0' 'x' >&2
printf 'TAIL-MARKER\n' >&2
printf '%s\n' '{"event":"planned","targets":["linux"],"excluded":[]}'
exit 0"#,
    );
    let (process, rx) =
        retry(|| sidecar.spawn_stream(&["build".to_string()], None, &BTreeMap::new(), &[]))
            .expect("可启动");
    let outcome = process.wait();
    assert!(outcome.success);
    assert!(!outcome.cancelled);
    assert_eq!(outcome.code, Some(0));
    assert!(
        outcome.stderr.len() <= 65_536,
        "stderr 应截断到 64 KiB，实际 {}",
        outcome.stderr.len()
    );
    assert!(outcome.stderr.ends_with("TAIL-MARKER\n"));
    let events: Vec<_> = rx.try_iter().collect();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event"], "planned");
}

#[test]
fn nonzero_exit_without_cancel_is_not_cancelled() {
    let dir = TempDir::new("fail");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"failed","stage":"compile","code":"polypack::E_COMPILE_0001"}'
echo '[polypack::E_COMPILE_0001] 编译失败' >&2
exit 1"#,
    );
    let (process, rx) =
        retry(|| sidecar.spawn_stream(&["build".to_string()], None, &BTreeMap::new(), &[]))
            .expect("可启动");
    let outcome = process.wait();
    assert!(!outcome.success);
    assert!(!outcome.cancelled);
    assert_eq!(outcome.code, Some(1));
    assert!(outcome.stderr.contains("E_COMPILE_0001"));
    let events: Vec<_> = rx.try_iter().collect();
    assert_eq!(events.len(), 1);
}

#[test]
fn drop_without_wait_does_not_leak_child() {
    let dir = TempDir::new("drop");
    let sidecar = dir.script("sleep 30\n");
    let (process, _rx) =
        retry(|| sidecar.spawn_stream(&["build".to_string()], None, &BTreeMap::new(), &[]))
            .expect("可启动");
    let pid = process.pid();
    drop(process);
    // 进程组已终止：轮询 kill -0 直到 ESRCH（给孙进程退出留一点余量）。
    let mut gone = false;
    for _ in 0..40 {
        if unsafe { libc::kill(-pid, 0) } != 0 {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(gone, "Drop 后子进程组仍存活");
}

#[test]
fn env_allowlist_blocks_unlisted_parent_vars_but_keeps_baseline() {
    let _guard = ONESHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("allowlist");
    let sidecar = dir.script(
        r#"printf '{"leak":"%s","home":"%s","path":"%s","foo":"%s"}\n' "${POLYPACK_TEST_SECRET_LEAK:-}" "${HOME:-}" "${PATH:-}" "${FOO:-}""#,
    );
    // SAFETY: 集成测试串行局部使用唯一变量名，随后清理。
    unsafe { std::env::set_var("POLYPACK_TEST_SECRET_LEAK", "should-not-leak") };
    let env = BTreeMap::from([("FOO".to_string(), "bar".to_string())]);
    let output =
        retry(|| sidecar.run_json(&["targets".to_string()], None, &env, &[])).expect("可运行");
    unsafe { std::env::remove_var("POLYPACK_TEST_SECRET_LEAK") };
    let event = &output.events[0];
    assert_eq!(event["leak"], "", "未列入白名单的父进程环境变量不得继承");
    assert_eq!(event["home"], std::env::var("HOME").unwrap_or_default());
    assert_eq!(event["path"], std::env::var("PATH").unwrap_or_default());
    assert_eq!(event["foo"], "bar");
}

#[test]
fn cancel_after_exit_records_intent() {
    let dir = TempDir::new("late-cancel");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"planned","targets":[],"excluded":[]}'
exit 0"#,
    );
    let (process, _rx) =
        retry(|| sidecar.spawn_stream(&["build".to_string()], None, &BTreeMap::new(), &[]))
            .expect("可启动");
    let handle = process.cancel_handle();
    // 让子进程自然退出；wait 尚未调用（模拟 UI 尚未消费 done 结果）。
    std::thread::sleep(Duration::from_millis(200));
    handle.cancel();
    let outcome = process.wait();
    assert!(outcome.cancelled, "退出后的取消意图也必须生效");
    assert!(!outcome.success);
}

fn pid_gone(pid: libc::pid_t) -> bool {
    for _ in 0..60 {
        let rc = unsafe { libc::kill(pid, 0) };
        if rc != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

#[test]
fn natural_exit_kills_process_group_members_before_returning() {
    let dir = TempDir::new("grandchild-pipe");
    let sidecar = dir.script(
        r#"sleep 30 &
printf '{"event":"child","pid":%s}\n' "$!"
printf '%s\n' '{"event":"planned","targets":[],"excluded":[]}'
exit 0"#,
    );
    let (process, rx) =
        retry(|| sidecar.spawn_stream(&["build".to_string()], None, &BTreeMap::new(), &[]))
            .expect("可启动");
    let child = rx
        .recv_timeout(Duration::from_secs(3))
        .expect("孙进程事件应到达");
    let grandchild = child["pid"].as_i64().expect("pid") as libc::pid_t;
    assert!(grandchild > 0);
    let started = Instant::now();
    let outcome = process.wait();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "孙进程持有管道时 wait 不得无限阻塞，实际 {:?}",
        started.elapsed()
    );
    assert!(outcome.success);
    assert!(!outcome.cancelled);
    assert_eq!(outcome.code, Some(0));
    assert!(pid_gone(grandchild), "自然退出后孙进程应已被清理");
}

#[test]
fn cancel_kills_term_ignoring_group_while_grandchild_holds_pipe_open() {
    let dir = TempDir::new("grandchild-cancel");
    let sidecar = dir.script(
        r#"trap '' TERM
sleep 30 &
printf '{"event":"child","pid":%s}\n' "$!"
wait"#,
    );
    let (process, rx) =
        retry(|| sidecar.spawn_stream(&["build".to_string()], None, &BTreeMap::new(), &[]))
            .expect("可启动");
    let handle = process.cancel_handle();
    let child = rx
        .recv_timeout(Duration::from_secs(3))
        .expect("孙进程事件应到达");
    let grandchild = child["pid"].as_i64().expect("pid") as libc::pid_t;
    let (tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(process.wait());
    });
    std::thread::sleep(Duration::from_millis(100));
    handle.cancel();
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("取消后 wait 应结束");
    assert!(outcome.cancelled);
    assert!(!outcome.success);
    assert!(pid_gone(grandchild), "取消后孙进程应已终结");
}

#[test]
fn run_json_spawns_in_process_group_and_releases_registry_on_exit() {
    let _guard = ONESHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("oneshot-ok");
    let sidecar = dir.script(
        r#"printf '%s\n' '{"event":"ok"}'
exit 0"#,
    );
    let output = retry(|| {
        sidecar.run_json(
            &["doctor".to_string()],
            Some(&dir.path),
            &BTreeMap::new(),
            &[],
        )
    })
    .expect("可运行");
    assert!(output.success);
    assert_eq!(output.events.len(), 1);
    assert!(polypack_gui_gtk::cancel::oneshot_snapshot().is_empty());

    let failing = TempDir::new("oneshot-fail");
    let failing_sidecar = failing.script("exit 7");
    let out =
        retry(|| failing_sidecar.run_json(&["doctor".to_string()], None, &BTreeMap::new(), &[]))
            .unwrap();
    assert_eq!(out.code, Some(7));
    assert!(polypack_gui_gtk::cancel::oneshot_snapshot().is_empty());
}

#[test]
fn run_json_is_tracked_and_cancellable_with_graceful_kill() {
    let _guard = ONESHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("oneshot-cancel");
    let sidecar = dir.script(
        r#"trap '' TERM
printf '{"event":"started"}\n'
sleep 30 &
wait"#,
    );
    let sidecar_thread = sidecar.clone();
    let cwd = dir.path.clone();
    let (tx, done_rx) = std::sync::mpsc::channel();
    let started = Instant::now();
    std::thread::spawn(move || {
        let result =
            sidecar_thread.run_json(&["doctor".to_string()], Some(&cwd), &BTreeMap::new(), &[]);
        let _ = tx.send(result);
    });
    let mut tracked = false;
    for _ in 0..80 {
        let snap = polypack_gui_gtk::cancel::oneshot_snapshot();
        if snap.iter().any(|(label, _)| label.contains("doctor")) {
            tracked = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(tracked, "run_json 任务应登记到全局登记表");
    polypack_gui_gtk::cancel::cancel_all_oneshots();
    let result = done_rx
        .recv_timeout(Duration::from_secs(4))
        .expect("取消后 run_json 应返回")
        .expect("run_json Ok");
    assert!(!result.success, "取消后 success 应为 false");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "TERM 忽略后应在宽限内 SIGKILL，实际 {:?}",
        started.elapsed()
    );
    assert!(polypack_gui_gtk::cancel::oneshot_snapshot().is_empty());
}

#[test]
fn run_json_caps_large_stdout_and_marks_truncated() {
    let _guard = ONESHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = TempDir::new("oneshot-cap");
    let sidecar = dir.script(
        r#"printf '{"event":"first"}\n'
head -c 17000000 /dev/zero | tr '\0' 'x'
printf '\n{"event":"last"}\n'"#,
    );
    let output = retry(|| {
        sidecar.run_json(
            &["scan".to_string()],
            Some(&dir.path),
            &BTreeMap::new(),
            &[],
        )
    })
    .expect("可运行");
    assert!(output.truncated, "超过上限应标记截断");
    assert_eq!(output.events.len(), 1, "只保留截断前的完整 JSON 行");
    assert_eq!(output.events[0]["event"], "first");
    assert!(polypack_gui_gtk::cancel::oneshot_snapshot().is_empty());
}

#[test]
fn cancel_registry_cancels_and_releases_active_handles() {
    let dir = TempDir::new("registry");
    let sidecar = dir.script("sleep 30\n");
    let (process, _rx) =
        retry(|| sidecar.spawn_stream(&["build".to_string()], None, &BTreeMap::new(), &[]))
            .expect("可启动");
    let handle = process.cancel_handle();
    let registry = CancelRegistry::default();
    registry.register(handle.clone());
    assert!(!registry.is_empty());
    let (tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(process.wait());
    });
    registry.cancel_all_and_wait(Duration::from_secs(2));
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("进程组应被取消");
    assert!(outcome.cancelled);
    assert!(!outcome.success);
    registry.release(&handle);
    assert!(registry.is_empty());
}
