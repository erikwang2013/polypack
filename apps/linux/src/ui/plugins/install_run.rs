//! 索引搜索/安装的运行、确认与结果渲染；「启用到项目」写回 [[plugins]] 后打开授权编辑。

use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{
    AddInstallInput, AddPluginInput, Grants, IndexInput, IndexPaths, InstalledPlugin,
    add_confirmation, add_plugin, build_plugin_add_args, build_plugin_search_args,
    check_index_files, effective_state_dir, preview_add_snippet, relative_to_root,
    validate_add_input,
};
use crate::ui::{AppState, widgets};

use super::install::InstallPage;
use super::install_cards::{append_add_report, result_card};
use super::{AddOutput, InstallOp, PluginsShared, RunKind, cards, config_save, run};

fn read_index_input(page: &InstallPage) -> IndexInput {
    IndexInput {
        index: page.index_entry.text().to_string(),
        index_signature: page.index_sig_entry.text().to_string(),
        revocations: page.revocations_entry.text().to_string(),
        revocations_signature: page.revocations_sig_entry.text().to_string(),
        trust_root: page.trust_root_entry.text().to_string(),
        revocations_trust_root: page.revocations_trust_root_entry.text().to_string(),
        state: page.state_entry.text().to_string(),
    }
}

fn fail(shared: &Rc<PluginsShared>, message: String) {
    shared.install_state.borrow_mut().error = Some(message);
    shared.ctx.refresh();
}

pub(crate) fn search_clicked(shared: &Rc<PluginsShared>) {
    if shared.install_running.borrow().active {
        return;
    }
    let page = &shared.page.install;
    let query = page.query_entry.text().to_string();
    let index = read_index_input(page);
    let base = super::base_dir(shared);
    if let Err(err) = check_index_files(&index, &base) {
        fail(shared, err);
        return;
    }
    let args = match build_plugin_search_args(&query, &index) {
        Ok(args) => args,
        Err(err) => {
            fail(shared, err);
            return;
        }
    };
    {
        let mut st = shared.install_state.borrow_mut();
        st.op = Some(InstallOp::Search);
        st.error = None;
        st.hint = None;
        st.search_error = None;
        st.search_results = None;
    }
    let done = shared.clone();
    run::launch(shared, RunKind::Install, args, move |finished| {
        let mut st = done.install_state.borrow_mut();
        st.op = None;
        if finished.ok() {
            if let Some(report) = finished.events.search.clone() {
                st.search_results = Some(Box::new(report));
            } else {
                st.search_error = Some(Box::new(finished));
            }
        } else {
            st.search_error = Some(Box::new(finished));
        }
        drop(st);
        done.ctx.refresh();
    });
}

fn add_summary(
    lang: &str,
    spec: &str,
    input: &AddInstallInput,
    paths: &IndexPaths,
    state_dir: &Path,
) -> String {
    let zh = lang != "en";
    let mut lines = vec![if zh {
        "将执行本地签名索引安装（只使用本地文件，不联网）：".to_string()
    } else {
        "About to install from the local signed index (local files only, offline):".to_string()
    }];
    lines.push(format!("spec: {spec}"));
    lines.push(format!("index: {}", paths.index.display()));
    lines.push(format!(
        "index signature: {}",
        paths.index_signature.display()
    ));
    lines.push(format!("revocations: {}", paths.revocations.display()));
    lines.push(format!(
        "revocations signature: {}",
        paths.revocations_signature.display()
    ));
    lines.push(format!("trust_root: {}", input.index.trust_root.trim()));
    lines.push(format!(
        "revocations_trust_root: {}",
        input.index.revocations_trust_root.trim()
    ));
    lines.push(format!("publisher_key: {}", input.publisher_key.trim()));
    lines.push(format!("state: {}", state_dir.display()));
    lines.push(String::new());
    lines.push(if zh {
        "将校验索引/吊销/制品签名、摘要与吊销状态（索引与吊销信任根必须是相互独立的密钥，否则报 E_PLUGIN_0011），并拒绝旧索引回滚；校验通过后只把 plugin.wasm 与 entry.json 写入状态目录，不执行插件。".to_string()
    } else {
        "Signatures (index, revocations, artifact), digest and revocation status are verified (index and revocations trust roots must be independent keys, otherwise E_PLUGIN_0011), and stale-index rollback is rejected; on success only plugin.wasm and entry.json are written to the state dir — the plugin is not executed.".to_string()
    });
    lines.join("\n")
}

fn launch_add(shared: &Rc<PluginsShared>, args: Vec<String>) {
    {
        let mut st = shared.install_state.borrow_mut();
        st.op = Some(InstallOp::Add);
        st.error = None;
        st.hint = None;
        st.add_output = None;
    }
    let done = shared.clone();
    run::launch(shared, RunKind::Install, args, move |finished| {
        let output = if finished.ok() {
            match finished.events.add.clone() {
                Some(report) => AddOutput::Ok(Box::new(report)),
                None => AddOutput::Failed(Box::new(run::local_finished(done.ctx.t_or(
                    "plugins.add_no_event",
                    "安装命令成功结束但未返回 plugin_add 事件（缺少安装回执）。",
                    "Install command succeeded but returned no plugin_add event (missing receipt).",
                )))),
            }
        } else {
            AddOutput::Failed(Box::new(finished))
        };
        let mut st = done.install_state.borrow_mut();
        st.op = None;
        st.add_output = Some(output);
        drop(st);
        done.ctx.refresh();
    });
}

pub(crate) fn add_clicked(shared: &Rc<PluginsShared>) {
    if shared.install_running.borrow().active {
        return;
    }
    let page = &shared.page.install;
    let input = AddInstallInput {
        spec: page.spec_entry.text().to_string(),
        index: read_index_input(page),
        publisher_key: page.publisher_key_entry.text().to_string(),
    };
    let base = super::base_dir(shared);
    let paths = match check_index_files(&input.index, &base) {
        Ok(paths) => paths,
        Err(err) => {
            fail(shared, err);
            return;
        }
    };
    let args = match build_plugin_add_args(&input) {
        Ok(args) => args,
        Err(err) => {
            fail(shared, err);
            return;
        }
    };
    let (lang, root) = {
        let state = shared.ctx.state.borrow();
        (
            state.lang().to_string(),
            state.project.as_ref().map(|project| project.root.clone()),
        )
    };
    let state_dir = effective_state_dir(root.as_deref(), &input.index.state);
    let spec = args.get(2).cloned().unwrap_or_else(|| input.spec.clone());
    let summary = add_summary(&lang, &spec, &input, &paths, &state_dir);
    let ctx = shared.ctx.clone();
    let heading = ctx.t_or(
        "plugins.confirm_install",
        "确认从本地索引安装？",
        "Install from local index?",
    );
    let confirm_label = ctx.t_or(
        "plugins.install_action",
        "安装到本地状态目录",
        "Install to local state",
    );
    let cancel_label = ctx.tr("common.cancel");
    let shared_confirm = shared.clone();
    widgets::confirm(
        &ctx.window,
        &heading,
        &summary,
        &confirm_label,
        &cancel_label,
        false,
        move || launch_add(&shared_confirm, args),
    );
}

pub(crate) fn cancel_clicked(shared: &Rc<PluginsShared>) {
    run::cancel(shared, RunKind::Install);
}

pub(crate) fn open_enable(shared: &Rc<PluginsShared>, plugin: &InstalledPlugin) {
    let Some(root) = shared
        .ctx
        .state
        .borrow()
        .project
        .as_ref()
        .map(|project| project.root.clone())
    else {
        let heading = shared.ctx.t_or(
            "plugins.need_project",
            "请先打开工程",
            "Open a project first",
        );
        let body = shared.ctx.t_or(
            "plugins.need_project_body",
            "请先在顶部打开工程（选择包含 polypack.toml 的目录），再管理项目插件。",
            "Open a project (the folder containing polypack.toml) from the top bar to manage project plugins.",
        );
        shared.ctx.show_message(&heading, &body);
        return;
    };
    let rel = match plugin.artifact_path.strip_prefix(&root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => {
            let heading = shared.ctx.t_or(
                "plugins.enable_outside_title",
                "无法直接启用",
                "Cannot enable directly",
            );
            let body = shared.ctx.t_or(
                "plugins.enable_outside_body",
                "已安装的制品位于工程根之外，无法写成相对 [[plugins]].path；请把状态目录设在工程内（例如默认 .polypack/plugin-index）后重新安装。",
                "The installed artifact is outside the project root and cannot be written as a relative [[plugins]].path; set the state dir under the project root (e.g. default .polypack/plugin-index) and reinstall.",
            );
            shared.ctx.show_message(&heading, &body);
            return;
        }
    };
    let input = AddPluginInput {
        id: plugin.id.clone(),
        path: rel,
        sri: (!plugin.sri.trim().is_empty()).then(|| plugin.sri.clone()),
        signature: None,
        trust_root: None,
    };
    let input = match validate_add_input(&input) {
        Ok(input) => input,
        Err(err) => {
            let heading =
                shared
                    .ctx
                    .t_or("plugins.edit_failed", "无法修改配置", "Cannot edit config");
            shared.ctx.show_message(&heading, &err);
            return;
        }
    };
    let snippet = match preview_add_snippet(&input) {
        Ok(snippet) => snippet,
        Err(err) => {
            let heading =
                shared
                    .ctx
                    .t_or("plugins.edit_failed", "无法修改配置", "Cannot edit config");
            shared.ctx.show_message(&heading, &err);
            return;
        }
    };
    let lang = shared.ctx.state.borrow().lang().to_string();
    let mut summary = add_confirmation(&lang, &snippet, &Grants::default());
    summary.push_str(&format!(
        "\n\n{}: {} · {}: {}",
        shared.ctx.t_or("plugins.version", "版本", "Version"),
        plugin.version,
        shared
            .ctx
            .t_or("plugins.source_install", "安装目录", "Install dir"),
        relative_to_root(&root, plugin.install_dir())
    ));
    summary.push_str(&format!(
        "\n{}",
        shared.ctx.t_or(
            "plugins.enable_note",
            "保存前会展示配置差异并确认；保存后自动打开「编辑授权」，默认无文件、无网络，只有你添加的授权才允许。",
            "A config diff is shown for confirmation before saving; after saving the grant editor opens automatically. No files or network by default; only what you add is allowed.",
        )
    ));
    let heading = shared.ctx.t_or(
        "plugins.confirm_enable",
        "确认启用到项目？",
        "Enable plugin in project?",
    );
    let shared_edit = shared.clone();
    let id = input.id.clone();
    config_save::request_edit(
        &shared_edit,
        &heading,
        summary,
        false,
        move |doc| add_plugin(doc, &input),
        Some(id),
    );
}

pub(crate) fn render(shared: &Rc<PluginsShared>, state: &AppState) {
    let ctx = &shared.ctx;
    let page = &shared.page.install;
    let running = shared.install_running.borrow().active;
    let cancelling = shared.install_running.borrow().cancelling;
    let (op, error, hint, search_results, search_error, add_output) = {
        let st = shared.install_state.borrow();
        (
            st.op,
            st.error.clone(),
            st.hint.clone(),
            st.search_results.clone(),
            st.search_error.clone(),
            st.add_output.clone(),
        )
    };
    page.search_btn.set_sensitive(!running);
    page.add_btn.set_sensitive(!running);
    page.cancel_btn.set_sensitive(running && !cancelling);
    let status = if running {
        let busy = match op {
            Some(InstallOp::Search) => state.t_or(
                "plugins.searching",
                "正在搜索本地索引…",
                "Searching local index…",
            ),
            Some(InstallOp::Add) => state.t_or(
                "plugins.installing",
                "正在安装（校验签名、吊销、摘要后落盘）…",
                "Installing (verifying signatures, revocations, digest before storing)…",
            ),
            None => state.t_or("plugins.running", "正在运行…", "Running…"),
        };
        if cancelling {
            format!(
                "{busy} {}",
                state.t_or("plugins.cancelling", "正在取消…", "Cancelling…")
            )
        } else {
            busy
        }
    } else if let Some(hint) = hint {
        hint
    } else {
        state.t_or(
            "plugins.install_idle",
            "就绪：所有操作只读写本地文件，不联网。",
            "Ready: all operations use local files only and stay offline.",
        )
    };
    page.status_label.set_text(&status);
    match &error {
        Some(err) => {
            page.error_label
                .set_text(&crate::ui::diagnostics::scrub_state(state, err));
            page.error_label.set_visible(true);
        }
        None => {
            page.error_label.set_visible(false);
            page.error_label.set_text("");
        }
    }

    widgets::clear_box(&page.results_box);
    let has_results = search_results
        .as_ref()
        .is_some_and(|report| !report.results.is_empty());
    page.results_empty
        .set_visible(search_results.is_some() && !has_results);
    if let Some(report) = &search_results {
        for result in &report.results {
            page.results_box
                .append(&result_card(shared, result, running));
        }
    }

    widgets::clear_box(&page.output_box);
    if let Some(output) = &add_output {
        match output {
            AddOutput::Ok(report) => {
                append_add_report(shared, state, &page.output_box, report, running)
            }
            AddOutput::Failed(finished) => cards::append_finished(
                ctx,
                &page.output_box,
                finished,
                "安装失败",
                "Install failed",
            ),
        }
    }
    if let Some(finished) = &search_error {
        cards::append_finished(ctx, &page.output_box, finished, "搜索失败", "Search failed");
    }
}
