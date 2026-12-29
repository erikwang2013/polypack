//! 仓库发布表单事件绑定：目录选择、按目标凭据覆盖行、预演/正式发布/取消。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use super::refresh::update_controls;
use super::run::{run_dry_run, run_release_clicked};
use super::{OverrideRow, ReleaseShared};

pub(crate) fn add_override_row(shared: &Rc<ReleaseShared>) {
    let row = widgets_row(shared);
    shared.page.overrides_box.append(&row.row);
    shared.overrides.borrow_mut().push(row);
    update_controls(shared);
}

fn widgets_row(shared: &Rc<ReleaseShared>) -> OverrideRow {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let target = gtk::Entry::new();
    target.set_placeholder_text(Some("target"));
    target.set_width_chars(14);
    let reference = gtk::Entry::new();
    reference.set_placeholder_text(Some("env:VAR / keyring[:name] / vault[:name]"));
    reference.set_hexpand(true);
    let remove_btn = gtk::Button::with_label("");
    shared
        .ctx
        .bind_text_or(&remove_btn, "common.remove", "移除", "Remove");
    remove_btn.add_css_class("flat");
    row.append(&target);
    row.append(&reference);
    row.append(&remove_btn);
    {
        let shared_rm = shared.clone();
        let row_rm = row.clone();
        remove_btn.connect_clicked(move |_| {
            shared_rm
                .overrides
                .borrow_mut()
                .retain(|item| item.row != row_rm);
            shared_rm.page.overrides_box.remove(&row_rm);
            update_controls(&shared_rm);
        });
    }
    OverrideRow {
        target,
        reference,
        row,
    }
}

fn choose_repo_dir(shared: &Rc<ReleaseShared>) {
    let chooser = gtk::FileDialog::new();
    chooser.set_title(&shared.ctx.t_or(
        "release.choose_repo_title",
        "选择仓库目录",
        "Choose repository directory",
    ));
    chooser.set_modal(true);
    let shared_pick = shared.clone();
    chooser.select_folder(
        Some(&shared.ctx.window),
        None::<&adw::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result
                && let Some(path) = file.path()
            {
                shared_pick
                    .page
                    .repo_entry
                    .set_text(&path.display().to_string());
            }
        },
    );
}

pub(crate) fn wire(shared: &Rc<ReleaseShared>) {
    {
        let shared_btn = shared.clone();
        shared.page.repo_btn.connect_clicked(move |_| {
            choose_repo_dir(&shared_btn);
        });
    }
    {
        let shared_btn = shared.clone();
        shared.page.add_override_btn.connect_clicked(move |_| {
            add_override_row(&shared_btn);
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
        shared.page.release_btn.connect_clicked(move |_| {
            run_release_clicked(&shared_btn);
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
}
