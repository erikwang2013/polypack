//! 插件页刷新入口：更新语言相关占位符并分发到三个子页渲染。

use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;

use crate::ui::AppState;

use super::{PluginsShared, install_run, project, tools};

pub(crate) fn refresh(shared: &Rc<PluginsShared>, state: &AppState) {
    let page = &shared.page.install;
    page.spec_entry.set_placeholder_text(Some(&state.t_or(
        "plugins.spec_placeholder",
        "dev.polypack.example@0.1.0",
        "dev.polypack.example@0.1.0",
    )));
    page.index_entry.set_placeholder_text(Some(&state.t_or(
        "plugins.index_placeholder",
        "/path/to/index.json 或索引目录",
        "/path/to/index.json or index directory",
    )));
    page.query_entry.set_placeholder_text(Some(&state.t_or(
        "plugins.query_placeholder",
        "留空列出全部；可按 id / 名称 / 摘要过滤",
        "Empty lists all; filter by id / name / summary",
    )));
    page.results_empty.set_text(&state.t_or(
        "plugins.search_empty",
        "索引中没有匹配且未被吊销的插件。",
        "No matching, non-revoked plugins in the index.",
    ));
    project::render(shared, state);
    install_run::render(shared, state);
    tools::render(shared, state);
}
