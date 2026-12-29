//! 流式 sidecar 运行封装：启动进程、注册取消、100 ms 轮询事件并回调完成。
//!
//! 页面只关心逐条事件与最终 [`StreamOutcome`]，不再各自复制轮询逻辑。

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use libadwaita as adw;
use serde_json::Value;

use crate::cancel::task_label;
use crate::sidecar::{CancelHandle, CancelRegistry, Sidecar, StreamOutcome};
use crate::ui::POLL_MS;

/// 一次流式调用的输入。
pub struct StreamSpec<'a> {
    pub args: &'a [String],
    pub cwd: Option<&'a Path>,
    pub env: &'a BTreeMap<String, String>,
    pub extra_path: &'a [String],
}

/// 启动流式 sidecar；事件在主线程按 [`POLL_MS`] 轮询交给 `on_event`，结束时调用 `on_done`。
pub fn start_stream(
    cancels: &CancelRegistry,
    sidecar: &Sidecar,
    spec: StreamSpec<'_>,
    mut on_event: impl FnMut(Value) + 'static,
    on_done: impl FnOnce(StreamOutcome) + 'static,
) -> Result<CancelHandle, String> {
    let (process, rx) = sidecar.spawn_stream(spec.args, spec.cwd, spec.env, spec.extra_path)?;
    let handle = process.cancel_handle();
    cancels.register_labeled(task_label(spec.args), handle.clone());

    let (done_tx, done_rx) = mpsc::channel::<StreamOutcome>();
    std::thread::spawn(move || {
        let outcome = process.wait();
        let _ = done_tx.send(outcome);
    });

    let mut on_done = Some(on_done);
    let cancels = cancels.clone();
    let poll_handle = handle.clone();
    adw::glib::timeout_add_local(Duration::from_millis(POLL_MS), move || {
        for value in rx.try_iter() {
            on_event(value);
        }
        let mut finish = |mut stream: StreamOutcome| {
            stream.cancelled = stream.cancelled || poll_handle.is_cancelled();
            cancels.release(&poll_handle);
            if let Some(callback) = on_done.take() {
                callback(stream);
            }
        };
        match done_rx.try_recv() {
            Ok(stream) => {
                finish(stream);
                adw::glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => adw::glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => {
                finish(StreamOutcome {
                    success: false,
                    code: None,
                    stderr: String::new(),
                    cancelled: false,
                });
                adw::glib::ControlFlow::Break
            }
        }
    });

    Ok(handle)
}
