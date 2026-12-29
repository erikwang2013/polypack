//! 密钥扫描结果与 pre-commit 钩子卡片的渲染。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::toolbox::scan::{self as scan_svc, HookState, ScanReport};
use crate::ui::toolbox::common;
use crate::ui::{Ctx, widgets};

use super::{ScanState, install_hook};

pub(super) fn render_report(
    ctx: &Ctx,
    box_: &gtk::Box,
    app: &crate::ui::AppState,
    report: &ScanReport,
    state: &Rc<RefCell<ScanState>>,
) {
    let summary = if app.lang() == "zh" {
        format!(
            "扫描 {} 个文件，命中 {} 处，跳过 {} 项{}",
            report.scanned,
            report.hits.len(),
            report.skipped.len(),
            if report.history {
                "（含 Git 历史）"
            } else {
                ""
            }
        )
    } else {
        format!(
            "Scanned {} files, {} hits, {} skipped{}",
            report.scanned,
            report.hits.len(),
            report.skipped.len(),
            if report.history {
                " (including Git history)"
            } else {
                ""
            }
        )
    };
    box_.append(&widgets::wrap(&summary));
    if report.hits.is_empty() {
        box_.append(&widgets::dim(&app.t_or(
            "toolbox.no_hits",
            "未检出疑似密钥材料。",
            "No potential secret material detected.",
        )));
    } else {
        let grid = gtk::Grid::new();
        grid.set_column_spacing(14);
        grid.set_row_spacing(8);
        grid.set_hexpand(true);
        let headers = [
            app.t_or("toolbox.hit_rule", "规则", "Rule"),
            app.t_or("toolbox.hit_path", "路径", "Path"),
            app.t_or("toolbox.hit_line", "行", "Line"),
            app.t_or("toolbox.hit_excerpt", "脱敏上下文", "Redacted excerpt"),
            app.t_or("toolbox.hit_hint", "修复提示", "Hint"),
        ];
        for (column, text) in headers.iter().enumerate() {
            grid.attach(&widgets::section(text), column as i32, 0, 1, 1);
        }
        for (index, hit) in report.hits.iter().enumerate() {
            let row = index as i32 + 1;
            grid.attach(&hit_cell(&hit.rule, 18), 0, row, 1, 1);
            grid.attach(&hit_cell(&hit.path, 30), 1, row, 1, 1);
            grid.attach(&hit_cell(&hit.line.to_string(), 6), 2, row, 1, 1);
            grid.attach(&hit_cell(&hit.excerpt, 36), 3, row, 1, 1);
            grid.attach(&hit_cell(&hit.hint, 32), 4, row, 1, 1);
        }
        box_.append(&grid);
    }
    if !report.skipped.is_empty() {
        let text = format!(
            "{}: {}",
            app.t_or("toolbox.skipped", "跳过", "Skipped"),
            report.skipped.join(", ")
        );
        box_.append(&widgets::dim(&text));
    }

    let card = common::card_box();
    card.append(&widgets::title(&app.t_or(
        "toolbox.hook_status",
        "提交钩子（.git/hooks/pre-commit）",
        "Commit hook (.git/hooks/pre-commit)",
    )));
    let root_dir = if report.dir.is_empty() {
        PathBuf::from(".")
    } else {
        PathBuf::from(&report.dir)
    };
    let hook = scan_svc::hook_state(&root_dir, &report.hook);
    let (state_text, state_class) = match hook {
        HookState::NoRepo => (
            app.t_or(
                "toolbox.hook_no_repo",
                "未找到 .git/hooks（不是 Git 仓库），无法安装提交钩子",
                "No .git/hooks found (not a Git repository); cannot install commit hook",
            ),
            "dim-label",
        ),
        HookState::NotInstalled => (
            app.t_or("toolbox.hook_not_installed", "未安装", "Not installed"),
            "dim-label",
        ),
        HookState::Managed => (
            app.t_or(
                "toolbox.hook_managed",
                "已安装（由 polypack 管理）",
                "Installed (managed by polypack)",
            ),
            "success",
        ),
        HookState::External => (
            app.t_or(
                "toolbox.hook_external",
                "存在外部 pre-commit 钩子（非 polypack 管理）",
                "An external pre-commit hook exists (not managed by polypack)",
            ),
            "error",
        ),
    };
    let state_label = widgets::wrap(&state_text);
    state_label.add_css_class(state_class);
    card.append(&state_label);
    let rel_path = scan_svc::hook_relative_path(&report.hook.path);
    card.append(&widgets::dim(&format!(
        "{}: {}",
        app.t_or("toolbox.hook_path", "路径", "Path"),
        rel_path
    )));
    card.append(&widgets::dim(&app.t_or(
        "toolbox.hook_fail_open",
        "钩子行为：提交前运行扫描；若找不到可执行 polypack 则 fail-open（放行提交并告警）。卸载方式：删除 .git/hooks/pre-commit。",
        "Hook behavior: runs the scan before commit; if the polypack binary is missing or not executable it fails open (allows the commit with a warning). To uninstall, delete .git/hooks/pre-commit.",
    )));
    match hook {
        HookState::NotInstalled => {
            let installing = state.borrow().installing;
            let btn = gtk::Button::with_label(&app.t_or(
                "toolbox.install_hook",
                "安装提交钩子",
                "Install commit hook",
            ));
            btn.set_sensitive(!installing);
            let ctx_btn = ctx.clone();
            let state_btn = state.clone();
            let dir = report.dir.clone();
            btn.connect_clicked(move |_| install_hook(&ctx_btn, &state_btn, dir.clone()));
            card.append(&btn);
        }
        HookState::External => {
            card.append(&widgets::wrap(&app.t_or(
                "toolbox.hook_external_hint",
                "外部钩子不会被自动覆盖；请先手动处理 .git/hooks/pre-commit，再重新扫描并安装。",
                "An external hook is never overwritten automatically; handle .git/hooks/pre-commit manually, then re-scan and install.",
            )));
        }
        HookState::NoRepo | HookState::Managed => {}
    }
    box_.append(&card);
}

fn hit_cell(text: &str, max_chars: i32) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_max_width_chars(max_chars);
    label.set_selectable(true);
    label
}
