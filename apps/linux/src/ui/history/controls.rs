//! 历史页交互：来源/成员/目标/条数、目录选择、打开历史文件与目录、自动刷新定时器。

use std::path::PathBuf;
use std::rc::Rc;

use adw::gio;
use adw::glib;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::history;
use crate::ui::{Ctx, widgets};

use super::{LIMIT_VALUES, Source, State, Ui};

const AUTO_REFRESH_SECS: u32 = 5;

pub(super) fn wire(ctx: &Ctx, ui: &Ui, state: &Rc<State>) {
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        ui.choose_btn.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(&ctx_btn.t_or(
                "history.choose_source_dir",
                "选择历史来源目录",
                "Choose history source folder",
            ));
            dialog.set_modal(true);
            let ctx_done = ctx_btn.clone();
            let state_done = state.clone();
            dialog.select_folder(
                Some(&ctx_btn.window),
                None::<&gio::Cancellable>,
                move |result| {
                    let Ok(file) = result else {
                        return;
                    };
                    let Some(path) = file.path() else {
                        return;
                    };
                    *state_done.source.borrow_mut() = Source::Folder(path);
                    *state_done.member.borrow_mut() = None;
                    *state_done.target.borrow_mut() = None;
                    *state_done.selected.borrow_mut() = None;
                    ctx_done.refresh();
                },
            );
        });
    }
    {
        let ctx_dd = ctx.clone();
        let state = state.clone();
        ui.source_dd.connect_selected_notify(move |dd| {
            if state.suppress.get() {
                return;
            }
            let chosen = state
                .source_list
                .borrow()
                .get(dd.selected() as usize)
                .cloned();
            let Some(chosen) = chosen else {
                return;
            };
            if *state.source.borrow() == chosen {
                return;
            }
            *state.source.borrow_mut() = chosen;
            *state.member.borrow_mut() = None;
            *state.target.borrow_mut() = None;
            *state.selected.borrow_mut() = None;
            ctx_dd.refresh();
        });
    }
    {
        let ctx_dd = ctx.clone();
        let state = state.clone();
        ui.member_dd.connect_selected_notify(move |dd| {
            if state.suppress.get() {
                return;
            }
            let chosen = dd
                .selected()
                .checked_sub(1)
                .and_then(|index| state.member_list.borrow().get(index as usize).cloned());
            let same = {
                let current = state.member.borrow();
                *current == chosen
            };
            if same {
                return;
            }
            *state.member.borrow_mut() = chosen;
            *state.target.borrow_mut() = None;
            *state.selected.borrow_mut() = None;
            ctx_dd.refresh();
        });
    }
    {
        let ctx_dd = ctx.clone();
        let state = state.clone();
        ui.target_dd.connect_selected_notify(move |dd| {
            if state.suppress.get() {
                return;
            }
            let chosen = dd
                .selected()
                .checked_sub(1)
                .and_then(|index| state.target_list.borrow().get(index as usize).cloned());
            let same = {
                let current = state.target.borrow();
                *current == chosen
            };
            if same {
                return;
            }
            *state.target.borrow_mut() = chosen;
            ctx_dd.refresh();
        });
    }
    {
        let ctx_dd = ctx.clone();
        let state = state.clone();
        ui.limit_dd.connect_selected_notify(move |dd| {
            if state.suppress.get() {
                return;
            }
            let value = LIMIT_VALUES
                .get(dd.selected() as usize)
                .copied()
                .unwrap_or(10);
            if state.limit.get() == value {
                return;
            }
            state.limit.set(value);
            ctx_dd.refresh();
        });
    }
    {
        let ctx_t = ctx.clone();
        let state = state.clone();
        ui.auto_switch.connect_active_notify(move |sw| {
            if state.suppress.get() {
                return;
            }
            if sw.is_active() {
                state.auto.set(true);
                if let Some(id) = state.timer.borrow_mut().take() {
                    id.remove();
                }
                let ctx_timeout = ctx_t.clone();
                let state_timeout = state.clone();
                let id = glib::timeout_add_seconds_local(AUTO_REFRESH_SECS, move || {
                    if !state_timeout.auto.get() {
                        return glib::ControlFlow::Break;
                    }
                    let root = state_timeout.current_root.borrow().clone();
                    if let Some(root) = root {
                        let sig = history::history_signature(&root);
                        let changed = {
                            let last = state_timeout.last_sig.borrow();
                            *last != sig
                        };
                        if changed {
                            *state_timeout.last_sig.borrow_mut() = sig;
                            ctx_timeout.refresh();
                        }
                    }
                    glib::ControlFlow::Continue
                });
                *state.timer.borrow_mut() = Some(id);
            } else {
                state.auto.set(false);
                if let Some(id) = state.timer.borrow_mut().take() {
                    id.remove();
                }
            }
        });
    }
    {
        let ctx_list = ctx.clone();
        let state = state.clone();
        ui.list.connect_row_activated(move |_, row| {
            let target = state.shown.borrow().get(row.index() as usize).cloned();
            let Some(target) = target else {
                return;
            };
            let same = {
                let selected = state.selected.borrow();
                selected.as_deref() == Some(target.as_str())
            };
            *state.selected.borrow_mut() = if same { None } else { Some(target) };
            ctx_list.refresh();
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        ui.open_file_btn.connect_clicked(move |_| {
            let file = {
                let active = state.active_file.borrow();
                active.as_ref().filter(|file| file.is_file()).cloned()
            };
            if let Some(file) = file {
                widgets::open_file(&ctx_btn.window, &file);
            }
        });
    }
    {
        let ctx_btn = ctx.clone();
        let state = state.clone();
        ui.open_dir_btn.connect_clicked(move |_| {
            let dir = {
                let active = state.active_file.borrow();
                active
                    .as_ref()
                    .and_then(|file| file.parent())
                    .filter(|dir| dir.is_dir())
                    .map(PathBuf::from)
            };
            if let Some(dir) = dir {
                widgets::open_directory(&ctx_btn, &dir);
            }
        });
    }
}
