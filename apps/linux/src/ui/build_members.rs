//! 构建页工作区成员选择与成员配置路径。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::build_plan::{member_config_path, workspace_member_id};
use crate::ui::AppState;

use super::build::BuildShared;

#[derive(Clone)]
pub(crate) struct MemberItem {
    pub id: String,
    pub raw: String,
}

impl BuildShared {
    /// 当前用于格式覆盖/预算读取的配置路径（工作区成员取其成员配置；工作区全部返回 `None`）。
    pub(crate) fn format_config_path(&self, state: &AppState) -> Option<std::path::PathBuf> {
        let project = state.project.as_ref()?;
        if !project.summary.is_workspace {
            return Some(project.config_path.clone());
        }
        let member = self.selected_member.borrow().clone()?;
        let raw = self
            .members
            .borrow()
            .iter()
            .find(|item| item.id == member)
            .map(|item| item.raw.clone())?;
        member_config_path(&project.root, &raw)
    }

    /// 工作区成员下拉：全部成员（`--workspace`）+ 每个成员（`--app <id>`）。
    pub(crate) fn render_members(&self, state: &AppState) {
        let Some(project) = &state.project else {
            self.page.member_box.set_visible(false);
            self.members.borrow_mut().clear();
            *self.selected_member.borrow_mut() = None;
            *self.rendered_members_sig.borrow_mut() = String::new();
            return;
        };
        if !project.summary.is_workspace {
            self.page.member_box.set_visible(false);
            self.members.borrow_mut().clear();
            *self.selected_member.borrow_mut() = None;
            *self.rendered_members_sig.borrow_mut() = String::new();
            return;
        }
        let raw_members: Vec<String> = project
            .summary
            .workspace_members
            .iter()
            .filter(|raw| crate::workspace::resolve_member(&project.root, raw).is_ok())
            .cloned()
            .collect();
        let raw_members = &raw_members;
        let sig = format!(
            "{}|{}|{}",
            project.config_path.display(),
            raw_members.join("\u{1f}"),
            state.lang()
        );
        if *self.rendered_members_sig.borrow() != sig {
            let items: Vec<MemberItem> = raw_members
                .iter()
                .map(|raw| MemberItem {
                    id: workspace_member_id(raw),
                    raw: raw.clone(),
                })
                .collect();
            {
                let mut selected = self.selected_member.borrow_mut();
                if let Some(id) = selected.as_ref()
                    && !items.iter().any(|item| &item.id == id)
                {
                    *selected = None;
                }
            }
            let mut labels = vec![state.t_or(
                "build.workspace_all",
                "全部成员（--workspace）",
                "All members (--workspace)",
            )];
            labels.extend(items.iter().map(|item| item.id.clone()));
            let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
            self.suppress_members.set(true);
            self.page
                .member_dd
                .set_model(Some(&gtk::StringList::new(&label_refs)));
            let selected_index = self
                .selected_member
                .borrow()
                .as_ref()
                .and_then(|id| items.iter().position(|item| &item.id == id))
                .map(|index| index as u32 + 1)
                .unwrap_or(0);
            self.page.member_dd.set_selected(selected_index);
            self.suppress_members.set(false);
            *self.members.borrow_mut() = items;
            *self.rendered_members_sig.borrow_mut() = sig;
        }
        self.page.member_box.set_visible(true);
    }
}
