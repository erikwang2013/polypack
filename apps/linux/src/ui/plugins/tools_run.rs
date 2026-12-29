//! 工具页按钮处理：参数校验、非空目录保护与流式启动。

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{build_plugin_check_args, build_plugin_digest_args, build_plugin_new_args};
use crate::ui::widgets;

use super::{PluginsShared, RunKind, ToolKind, ToolOutput, run};

fn fail(shared: &Rc<PluginsShared>, message: String) {
    shared.tools_state.borrow_mut().error = Some(message);
    shared.ctx.refresh();
}

fn resolve_target(base: &Path, raw: &str) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn dir_non_empty(path: &Path) -> bool {
    path.is_dir()
        && std::fs::read_dir(path)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false)
}

fn launch_tool(shared: &Rc<PluginsShared>, kind: ToolKind, args: Vec<String>) {
    {
        let mut st = shared.tools_state.borrow_mut();
        st.op = Some(kind);
        st.error = None;
        st.output = None;
    }
    let done = shared.clone();
    run::launch(shared, RunKind::Tools, args, move |finished| {
        let output = match kind {
            ToolKind::New => {
                if finished.ok() {
                    match finished.events.new.clone() {
                        Some(report) => ToolOutput::New(Box::new(report)),
                        None => ToolOutput::Failed {
                            kind,
                            finished: Box::new(run::local_finished(done.ctx.t_or(
                                "plugins.no_new_event",
                                "新建命令成功结束但未返回 plugin-new 事件。",
                                "New command succeeded but returned no plugin-new event.",
                            ))),
                        },
                    }
                } else {
                    ToolOutput::Failed {
                        kind,
                        finished: Box::new(finished),
                    }
                }
            }
            ToolKind::Check => match finished.events.check.clone() {
                Some(report) => {
                    let failure = if finished.ok() {
                        None
                    } else {
                        Some(Box::new(finished))
                    };
                    ToolOutput::Check(Box::new(report), failure)
                }
                None => ToolOutput::Failed {
                    kind,
                    finished: Box::new(finished),
                },
            },
            ToolKind::Digest => {
                if finished.ok() {
                    match finished.events.digest.clone() {
                        Some(report) => ToolOutput::Digest(Box::new(report)),
                        None => ToolOutput::Failed {
                            kind,
                            finished: Box::new(run::local_finished(done.ctx.t_or(
                                "plugins.no_digest_event",
                                "摘要命令成功结束但未返回 plugin-digest 事件。",
                                "Digest command succeeded but returned no plugin-digest event.",
                            ))),
                        },
                    }
                } else {
                    ToolOutput::Failed {
                        kind,
                        finished: Box::new(finished),
                    }
                }
            }
        };
        let mut st = done.tools_state.borrow_mut();
        st.op = None;
        st.output = Some(output);
        drop(st);
        done.ctx.refresh();
    });
}

pub(super) fn new_clicked(shared: &Rc<PluginsShared>) {
    if shared.tools_running.borrow().active {
        return;
    }
    let page = &shared.page.tools;
    let id = page.new_id.text().to_string();
    let dir_text = page.new_dir.text().to_string();
    let dir_trimmed = dir_text.trim();
    let force = page.new_force.is_active();
    let dir_opt = (!dir_trimmed.is_empty()).then_some(dir_trimmed);
    let args = match build_plugin_new_args(&id, dir_opt, force) {
        Ok(args) => args,
        Err(err) => {
            fail(shared, err);
            return;
        }
    };
    let base = super::base_dir(shared);
    let target = match dir_opt {
        Some(dir) => resolve_target(&base, dir),
        None => base.join(id.trim()),
    };
    let non_empty = dir_non_empty(&target);
    if non_empty && !force {
        fail(
            shared,
            shared.ctx.t_or(
                "plugins.new_non_empty",
                &format!(
                    "目标目录非空：{}；请勾选「强制覆盖（--force）」或选择空目录（E_INIT_0001）。",
                    target.display()
                ),
                &format!(
                    "Target dir is non-empty: {}; enable Force (--force) or choose an empty dir (E_INIT_0001).",
                    target.display()
                ),
            ),
        );
        return;
    }
    if non_empty {
        let ctx = shared.ctx.clone();
        let heading = ctx.t_or(
            "plugins.confirm_force",
            "确认强制写入非空目录？",
            "Force-create in a non-empty directory?",
        );
        let body = ctx.t_or(
            "plugins.confirm_force_body",
            &format!(
                "目标目录非空：{}\n--force 会覆盖同名脚手架文件；继续前请确认目录内容。",
                target.display()
            ),
            &format!(
                "Target dir is non-empty: {}\n--force overwrites scaffold files with the same names; check the directory before continuing.",
                target.display()
            ),
        );
        let confirm_label = ctx.t_or("plugins.force_action", "强制新建", "Force create");
        let cancel_label = ctx.tr("common.cancel");
        let shared_confirm = shared.clone();
        widgets::confirm(
            &ctx.window,
            &heading,
            &body,
            &confirm_label,
            &cancel_label,
            true,
            move || launch_tool(&shared_confirm, ToolKind::New, args),
        );
        return;
    }
    launch_tool(shared, ToolKind::New, args);
}

pub(super) fn check_clicked(shared: &Rc<PluginsShared>) {
    if shared.tools_running.borrow().active {
        return;
    }
    let dir = shared.page.tools.check_dir.text().to_string();
    let args = match build_plugin_check_args(&dir) {
        Ok(args) => args,
        Err(err) => {
            fail(shared, err);
            return;
        }
    };
    let target = resolve_target(&super::base_dir(shared), dir.trim());
    if !target.is_dir() {
        fail(
            shared,
            shared.ctx.t_or(
                "plugins.check_missing",
                &format!("插件工程目录不存在或不是目录：{}", target.display()),
                &format!(
                    "Plugin project dir does not exist or is not a directory: {}",
                    target.display()
                ),
            ),
        );
        return;
    }
    launch_tool(shared, ToolKind::Check, args);
}

pub(super) fn digest_clicked(shared: &Rc<PluginsShared>) {
    if shared.tools_running.borrow().active {
        return;
    }
    let path = shared.page.tools.digest_path.text().to_string();
    let args = match build_plugin_digest_args(&path) {
        Ok(args) => args,
        Err(err) => {
            fail(shared, err);
            return;
        }
    };
    let target = resolve_target(&super::base_dir(shared), path.trim());
    if !target.is_file() {
        fail(
            shared,
            shared.ctx.t_or(
                "plugins.digest_missing",
                &format!("wasm 文件不存在：{}", target.display()),
                &format!("wasm file does not exist: {}", target.display()),
            ),
        );
        return;
    }
    launch_tool(shared, ToolKind::Digest, args);
}
