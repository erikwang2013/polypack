//! 商店提审表单事件绑定：下拉联动、代码包/材料选择与动作按钮。

use std::path::PathBuf;
use std::rc::Rc;

use adw::gio::prelude::FileExt;
use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::{DEFAULT_LOCALE, channel_state, locate_package};

use super::refresh::refresh_package_info;
use super::run::{
    confirm_and_start, run_check_metadata, run_dry_run, run_submit_clicked, start_flow,
};
use super::{RunKind, Shared};

fn set_package_path(shared: &Shared, path: PathBuf) {
    shared.package_manual.set(true);
    *shared.package_auto.borrow_mut() = None;
    shared.suppress.set(true);
    shared
        .page
        .package_entry
        .set_text(&path.display().to_string());
    shared.suppress.set(false);
    let state = shared.ctx.state.borrow().clone();
    refresh_package_info(shared, &state);
}

fn choose_package(shared: &Shared, folder: bool) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(&shared.ctx.t_or(
        "publish.choose_package_title",
        "选择代码包",
        "Choose package",
    ));
    chooser.set_modal(true);
    if folder {
        let shared_pick = shared.clone();
        chooser.select_folder(
            Some(&shared.ctx.window),
            None::<&adw::gio::Cancellable>,
            move |result| {
                if let Ok(file) = result
                    && let Some(path) = file.path()
                {
                    set_package_path(&shared_pick, path);
                }
            },
        );
    } else {
        let shared_pick = shared.clone();
        chooser.open(
            Some(&shared.ctx.window),
            None::<&adw::gio::Cancellable>,
            move |result| {
                if let Ok(file) = result
                    && let Some(path) = file.path()
                {
                    set_package_path(&shared_pick, path);
                }
            },
        );
    }
}

pub(crate) fn wire(shared: &Shared) {
    {
        let shared_dd = shared.clone();
        let dd = shared.page.target_dd.clone();
        dd.connect_selected_notify(move |dd| {
            if shared_dd.suppress.get() {
                return;
            }
            let index = dd.selected() as usize;
            let target = shared_dd.rendered_targets.borrow().get(index).cloned();
            if let Some(target) = target {
                *shared_dd.selected_target.borrow_mut() = Some(target);
                *shared_dd.selected_channel.borrow_mut() = None;
                shared_dd.ctx.refresh();
            }
        });
    }
    {
        let shared_dd = shared.clone();
        let dd = shared.page.channel_dd.clone();
        dd.connect_selected_notify(move |dd| {
            if shared_dd.suppress.get() {
                return;
            }
            let index = dd.selected() as usize;
            let channel = shared_dd.rendered_channels.borrow().get(index).cloned();
            if let Some(channel) = channel {
                *shared_dd.selected_channel.borrow_mut() = Some(channel);
                shared_dd.ctx.refresh();
            }
        });
    }
    {
        let shared_dd = shared.clone();
        let dd = shared.page.materials_dd.clone();
        dd.connect_selected_notify(move |dd| {
            if shared_dd.suppress.get() {
                return;
            }
            let index = dd.selected() as usize;
            let choice = shared_dd.rendered_modes.borrow().get(index).copied();
            if let Some(choice) = choice {
                *shared_dd.selected_materials.borrow_mut() = choice;
                shared_dd.ctx.refresh();
            }
        });
    }
    {
        let shared_dd = shared.clone();
        let dd = shared.page.locale_dd.clone();
        dd.connect_selected_notify(move |dd| {
            if shared_dd.suppress.get() {
                return;
            }
            let index = dd.selected() as usize;
            let choices = shared_dd.rendered_locales.borrow().1.clone();
            if let Some(locale) = choices.get(index).cloned() {
                *shared_dd.selected_locale.borrow_mut() = Some(locale);
                shared_dd.ctx.refresh();
            }
        });
    }
    {
        let shared_btn = shared.clone();
        let entry = shared.page.package_entry.clone();
        entry.connect_changed(move |_| {
            if shared_btn.suppress.get() {
                return;
            }
            shared_btn.package_manual.set(true);
            *shared_btn.package_auto.borrow_mut() = None;
            let state = shared_btn.ctx.state.borrow().clone();
            refresh_package_info(&shared_btn, &state);
        });
    }
    {
        let shared_btn = shared.clone();
        let btn = shared.page.package_btn.clone();
        btn.connect_clicked(move |_| {
            let (root, target) = {
                let state = shared_btn.ctx.state.borrow();
                let Some(project) = &state.project else {
                    return;
                };
                (
                    project.root.clone(),
                    shared_btn
                        .selected_target
                        .borrow()
                        .clone()
                        .unwrap_or_default(),
                )
            };
            let candidate = locate_package(&root, &target);
            let text = candidate
                .as_ref()
                .map(|item| item.path.display().to_string())
                .unwrap_or_default();
            shared_btn.package_manual.set(false);
            shared_btn.suppress.set(true);
            shared_btn.page.package_entry.set_text(&text);
            shared_btn.suppress.set(false);
            *shared_btn.package_auto.borrow_mut() = candidate;
            *shared_btn.package_target.borrow_mut() = Some(target);
            let state = shared_btn.ctx.state.borrow().clone();
            refresh_package_info(&shared_btn, &state);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.choose_file_btn.connect_clicked(move |_| {
            choose_package(&shared_btn, false);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.choose_dir_btn.connect_clicked(move |_| {
            choose_package(&shared_btn, true);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.signing_btn.connect_clicked(move |_| {
            shared_btn.ctx.navigate("signing");
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.materials_choose_btn.connect_clicked(move |_| {
            let chooser = gtk::FileDialog::new();
            chooser.set_title(&shared_btn.ctx.t_or(
                "publish.choose_materials",
                "选择材料 JSON",
                "Choose materials JSON",
            ));
            chooser.set_modal(true);
            let shared_pick = shared_btn.clone();
            chooser.open(
                Some(&shared_btn.ctx.window),
                None::<&adw::gio::Cancellable>,
                move |result| {
                    if let Ok(file) = result
                        && let Some(path) = file.path()
                    {
                        shared_pick
                            .page
                            .materials_entry
                            .set_text(&path.display().to_string());
                    }
                },
            );
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.edit_metadata_btn.connect_clicked(move |_| {
            let details = {
                let state = shared_btn.ctx.state.borrow();
                let Some(project) = &state.project else {
                    return;
                };
                let target = shared_btn
                    .selected_target
                    .borrow()
                    .clone()
                    .unwrap_or_default();
                let channel = shared_btn
                    .selected_channel
                    .borrow()
                    .clone()
                    .unwrap_or_default();
                let Some(platform) = channel_state(&target, &channel).metadata_platform else {
                    return;
                };
                let locale = shared_btn
                    .selected_locale
                    .borrow()
                    .clone()
                    .unwrap_or_else(|| DEFAULT_LOCALE.to_string());
                (
                    project.config_path.clone(),
                    project.root.join("store").join("metadata"),
                    platform,
                    locale,
                )
            };
            let shared_saved = shared_btn.clone();
            super::meta_dialog::open(
                &shared_btn.ctx,
                details.0,
                details.1,
                details.2,
                details.3,
                Rc::new(move |saved_locale: String| {
                    *shared_saved.selected_locale.borrow_mut() = Some(saved_locale);
                    shared_saved.ctx.refresh();
                }),
            );
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.check_btn.connect_clicked(move |_| {
            run_check_metadata(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.dry_run_btn.connect_clicked(move |_| {
            run_dry_run(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.submit_btn.connect_clicked(move |_| {
            run_submit_clicked(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        let btn = shared.page.cancel_btn.clone();
        btn.clone().connect_clicked(move |_| {
            let handle = shared_btn.running.borrow().cancel.clone();
            if let Some(handle) = handle {
                handle.cancel();
            }
            shared_btn.running.borrow_mut().cancelling = true;
            btn.set_sensitive(false);
            shared_btn.ctx.refresh();
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.rerun_btn.connect_clicked(move |_| {
            if shared_btn.running.borrow().active {
                return;
            }
            let Some(last) = shared_btn.last_request.borrow().clone() else {
                return;
            };
            match last.kind {
                RunKind::Submit => confirm_and_start(&shared_btn, last),
                _ => start_flow(&shared_btn, last),
            }
        });
    }
}
