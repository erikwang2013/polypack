//! 构建页信号接线：模式切换、工作区成员、选择全部可达目标、profile、复制命令与开始/取消。

use adw::prelude::*;
use libadwaita as adw;

use super::build::BuildShared;
use super::build_output::refresh_output;

pub(crate) fn wire_handlers(shared: &BuildShared) {
    // 模式切换：持久化到 settings.mode
    for advanced in [false, true] {
        let shared = shared.clone();
        let button = if advanced {
            shared.page.advanced_btn.clone()
        } else {
            shared.page.simple_btn.clone()
        };
        button.connect_toggled(move |btn| {
            if shared.suppress_mode.get() || !btn.is_active() {
                return;
            }
            let desired = if advanced { "advanced" } else { "simple" };
            if shared.ctx.state.borrow().settings.mode == desired {
                return;
            }
            shared
                .ctx
                .update_settings_or_show(|settings| settings.mode = desired.to_string());
        });
    }
    // 工作区成员下拉
    {
        let shared = shared.clone();
        let dropdown = shared.page.member_dd.clone();
        dropdown.connect_selected_notify(move |dd| {
            if shared.suppress_members.get() {
                return;
            }
            let selected = dd.selected();
            let id = if selected == 0 {
                None
            } else {
                shared
                    .members
                    .borrow()
                    .get(selected as usize - 1)
                    .map(|item| item.id.clone())
            };
            *shared.selected_member.borrow_mut() = id;
            *shared.formats_sig.borrow_mut() = String::new();
            shared.ctx.refresh();
        });
    }
    // 选择全部可达目标（--target all）
    {
        let shared = shared.clone();
        let button = shared.page.select_all_btn.clone();
        button.connect_clicked(move |_| shared.activate_all_reachable());
    }
    // profile 下拉（高级模式）
    {
        let shared = shared.clone();
        let dropdown = shared.page.profile_dd.clone();
        dropdown.connect_selected_notify(move |dd| {
            if shared.suppress_profile.get() {
                return;
            }
            let selected = dd.selected().min(1);
            let profile = if selected == 1 { "ci" } else { "local" };
            let previous = shared.ctx.state.borrow().settings.default_profile.clone();
            let saved = if previous == profile {
                true
            } else {
                shared.ctx.update_settings_or_show(|settings| {
                    settings.default_profile = profile.to_string()
                })
            };
            shared.profile.set(if saved {
                selected
            } else if previous == "ci" {
                1
            } else {
                0
            });
            shared.update_command();
            shared.update_controls();
        });
    }
    // 等效命令复制与项目页跳转
    {
        let ctx = shared.ctx.clone();
        let label = shared.page.cmd_label.clone();
        shared.page.copy_cmd_btn.connect_clicked(move |_| {
            ctx.window.clipboard().set_text(&label.text());
        });
    }
    {
        let ctx = shared.ctx.clone();
        shared
            .page
            .config_btn
            .connect_clicked(move |_| ctx.navigate("project"));
    }
    // 开始 / 取消
    {
        let shared = shared.clone();
        let button = shared.page.start_btn.clone();
        button.connect_clicked(move |_| shared.start_build());
    }
    {
        let shared = shared.clone();
        let button = shared.page.cancel_btn.clone();
        button.connect_clicked(move |_| {
            let handle = shared.running.borrow().cancel.clone();
            if let Some(handle) = handle {
                handle.cancel();
            }
            shared.running.borrow_mut().cancelling = true;
            shared.page.cancel_btn.set_sensitive(false);
            let ui = shared.ui_state.borrow().clone();
            refresh_output(&shared, &ui, true, true, false);
        });
    }
}
