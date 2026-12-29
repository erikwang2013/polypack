//! 命令面板（Ctrl+K）：过滤页面与快捷动作，方向键选择、Enter 执行、Esc 关闭。

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::{glib, gtk};
use libadwaita as adw;

use crate::ui::{
    Ctx, NAV_ITEMS, actions, header, help, reload_doctor, reload_targets, shortcuts, widgets,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    Navigate(&'static str),
    NewProject,
    OpenProject,
    OpenConfig,
    Recheck,
    OpenLogs,
    ExportDiagnostics,
    ToggleLanguage,
    Shortcuts,
    About,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteEntry {
    pub label: String,
    /// 额外匹配词：页面 id、另一语言名称与动作关键词。
    pub keywords: String,
    pub action: PaletteAction,
}

/// 空格分词、大小写不敏感的子串过滤；空查询返回全部。
pub fn filter_entries(entries: &[PaletteEntry], query: &str) -> Vec<usize> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|token| token.to_lowercase())
        .collect();
    entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            if tokens.is_empty() {
                return Some(index);
            }
            let haystack = format!("{} {}", entry.label, entry.keywords).to_lowercase();
            tokens
                .iter()
                .all(|token| haystack.contains(token))
                .then_some(index)
        })
        .collect()
}

pub fn build_entries(ctx: &Ctx) -> Vec<PaletteEntry> {
    let state = ctx.state.borrow();
    let mut entries = Vec::new();
    for (id, key) in NAV_ITEMS {
        entries.push(PaletteEntry {
            label: state.tr(key),
            keywords: format!(
                "{id} {} {}",
                state.strings.get("zh", key),
                state.strings.get("en", key)
            ),
            action: PaletteAction::Navigate(id),
        });
    }
    let mut push = |key: &'static str,
                    zh: &'static str,
                    en: &'static str,
                    keywords: &str,
                    action: PaletteAction| {
        entries.push(PaletteEntry {
            label: state.t_or(key, zh, en),
            keywords: keywords.to_string(),
            action,
        });
    };
    push(
        "home.new_project",
        "新建项目",
        "New project",
        "new project init wizard",
        PaletteAction::NewProject,
    );
    push(
        "palette.open_project",
        "打开项目…",
        "Open project…",
        "open folder load",
        PaletteAction::OpenProject,
    );
    push(
        "header.open_config_file",
        "打开配置文件…",
        "Open config file…",
        "open config toml",
        PaletteAction::OpenConfig,
    );
    push(
        "common.recheck",
        "重新检测",
        "Re-check",
        "recheck doctor refresh environment",
        PaletteAction::Recheck,
    );
    push(
        "settings.open_log_dir",
        "打开日志目录",
        "Open log folder",
        "logs folder applog",
        PaletteAction::OpenLogs,
    );
    push(
        "settings.export_diagnostics",
        "导出脱敏诊断包",
        "Export redacted diagnostics",
        "diagnostics export bundle",
        PaletteAction::ExportDiagnostics,
    );
    push(
        "palette.toggle_lang",
        "切换语言（中 / EN）",
        "Toggle language (中文 / EN)",
        "language locale zh en",
        PaletteAction::ToggleLanguage,
    );
    push(
        "shortcuts.title",
        "快捷键速查",
        "Keyboard shortcuts",
        "shortcuts keys help",
        PaletteAction::Shortcuts,
    );
    push(
        "help.about_title",
        "关于 PolyPack",
        "About PolyPack",
        "about version license",
        PaletteAction::About,
    );
    entries
}

fn run_action(ctx: &Ctx, action: PaletteAction) {
    match action {
        PaletteAction::Navigate(name) => ctx.navigate(name),
        PaletteAction::NewProject => actions::new_project_dialog(ctx),
        PaletteAction::OpenProject => header::open_project_dialog(ctx),
        PaletteAction::OpenConfig => header::open_config_dialog(ctx),
        PaletteAction::Recheck => {
            reload_doctor(ctx);
            reload_targets(ctx, None, false);
        }
        PaletteAction::OpenLogs => help::open_log_dir(ctx),
        PaletteAction::ExportDiagnostics => help::export_diagnostics(ctx),
        PaletteAction::ToggleLanguage => {
            let next = if ctx.state.borrow().lang() == "zh" {
                "en"
            } else {
                "zh"
            };
            ctx.update_settings_or_show(|settings| settings.lang = next.to_string());
        }
        PaletteAction::Shortcuts => shortcuts::show_cheatsheet(ctx),
        PaletteAction::About => help::show_about(ctx),
    }
}

fn apply_filter(
    list: &gtk::ListBox,
    entries: &[PaletteEntry],
    visible: &Rc<RefCell<Vec<usize>>>,
    query: &str,
    empty: &gtk::Label,
) {
    widgets::clear_list(list);
    let matched = filter_entries(entries, query);
    for index in &matched {
        let row = gtk::ListBoxRow::new();
        let label = widgets::label(&entries[*index].label);
        label.set_xalign(0.0);
        label.set_margin_top(8);
        label.set_margin_bottom(8);
        label.set_margin_start(10);
        label.set_margin_end(10);
        row.set_child(Some(&label));
        list.append(&row);
    }
    *visible.borrow_mut() = matched;
    if let Some(row) = list.row_at_index(0) {
        list.select_row(Some(&row));
    }
    empty.set_visible(visible.borrow().is_empty());
}

fn move_selection(list: &gtk::ListBox, visible: &Rc<RefCell<Vec<usize>>>, delta: i32) {
    let count = visible.borrow().len() as i32;
    if count == 0 {
        return;
    }
    let current = list
        .selected_row()
        .map(|row| row.index().clamp(0, count - 1))
        .unwrap_or(0);
    let next = if delta < 0 {
        if current == 0 { count - 1 } else { current - 1 }
    } else if current + 1 >= count {
        0
    } else {
        current + 1
    };
    if let Some(row) = list.row_at_index(next) {
        list.select_row(Some(&row));
    }
}

/// 打开命令面板；引导流程期间不弹出。
pub fn open(ctx: &Ctx) {
    if ctx.state.borrow().onboarding_active {
        return;
    }
    let entries = Rc::new(build_entries(ctx));
    let window = gtk::Window::builder()
        .title(ctx.t_or("palette.title", "命令面板", "Command palette"))
        .transient_for(&ctx.window)
        .modal(true)
        .default_width(560)
        .default_height(420)
        .build();

    let root = widgets::vbox(8);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some(&ctx.t_or(
        "palette.placeholder",
        "搜索页面或动作…",
        "Search pages or actions…",
    )));
    root.append(&entry);
    let empty = widgets::dim(&ctx.t_or("palette.empty", "无匹配项", "No matches"));
    empty.set_visible(false);
    root.append(&empty);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    root.append(&widgets::scrolled(&list, true));
    window.set_child(Some(&root));

    let visible: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
    apply_filter(&list, &entries, &visible, "", &empty);

    let trigger: Rc<dyn Fn()> = {
        let ctx = ctx.clone();
        let window = window.clone();
        let list = list.clone();
        let entries = entries.clone();
        let visible = visible.clone();
        Rc::new(move || {
            let Some(row) = list.selected_row() else {
                return;
            };
            let Some(&entry_index) = visible.borrow().get(row.index() as usize) else {
                return;
            };
            let Some(item) = entries.get(entry_index) else {
                return;
            };
            let action = item.action;
            window.close();
            run_action(&ctx, action);
        })
    };
    {
        let trigger = trigger.clone();
        entry.connect_activate(move |_| trigger());
    }
    {
        let trigger = trigger.clone();
        list.connect_row_activated(move |_, _| trigger());
    }
    {
        let list_rows = list.clone();
        let entries_filter = entries.clone();
        let visible_filter = visible.clone();
        let empty_filter = empty.clone();
        entry.connect_search_changed(move |entry| {
            apply_filter(
                &list_rows,
                &entries_filter,
                &visible_filter,
                entry.text().as_str(),
                &empty_filter,
            );
        });
    }
    {
        let controller = gtk::EventControllerKey::new();
        controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        let list_rows = list.clone();
        let window_key = window.clone();
        let trigger_key = trigger.clone();
        let visible_key = visible.clone();
        controller.connect_key_pressed(move |_, keyval, _, _| {
            match keyval.name().as_deref().unwrap_or("") {
                "Escape" => {
                    window_key.close();
                    glib::Propagation::Stop
                }
                "Up" => {
                    move_selection(&list_rows, &visible_key, -1);
                    glib::Propagation::Stop
                }
                "Down" => {
                    move_selection(&list_rows, &visible_key, 1);
                    glib::Propagation::Stop
                }
                "Return" | "KP_Enter" => {
                    trigger_key();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        window.add_controller(controller);
    }
    window.present();
    entry.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<PaletteEntry> {
        vec![
            PaletteEntry {
                label: "构建".to_string(),
                keywords: "build nav.build Build 构建".to_string(),
                action: PaletteAction::Navigate("build"),
            },
            PaletteEntry {
                label: "设置".to_string(),
                keywords: "settings nav.settings Settings 设置".to_string(),
                action: PaletteAction::Navigate("settings"),
            },
            PaletteEntry {
                label: "新建项目".to_string(),
                keywords: "new project init wizard".to_string(),
                action: PaletteAction::NewProject,
            },
        ]
    }

    #[test]
    fn filter_is_case_insensitive_and_token_based() {
        let entries = sample();
        assert_eq!(filter_entries(&entries, ""), vec![0, 1, 2]);
        assert_eq!(filter_entries(&entries, "   "), vec![0, 1, 2]);
        assert_eq!(filter_entries(&entries, "BUILD"), vec![0]);
        assert_eq!(filter_entries(&entries, "设"), vec![1]);
        assert_eq!(filter_entries(&entries, "new proj"), vec![2]);
        assert_eq!(filter_entries(&entries, "settings nav"), vec![1]);
        assert!(filter_entries(&entries, "zzz").is_empty());
    }
}
