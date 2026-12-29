//! 侧栏导航：按设计分组（工作台 / 构建 / 签名 / 发布 / 扩展 / 记录 / 设置）并支持语言切换重译。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::nav::NAV_GROUPS;
use crate::ui::{Ctx, NAV_ITEMS, widgets};

pub fn build(ctx: &Ctx) -> adw::NavigationPage {
    let nav_list = ctx.nav_list.clone();
    let mut rows: Vec<gtk::ListBoxRow> = Vec::new();
    let mut nav_labels: Vec<(gtk::Label, &'static str)> = Vec::new();
    let mut group_labels: Vec<(gtk::Label, &'static str, &'static str, &'static str)> = Vec::new();
    let mut cursor = 0usize;
    for (key, zh, en, count) in NAV_GROUPS {
        let header_label = widgets::label(&ctx.t_or(key, zh, en));
        header_label.add_css_class("heading");
        header_label.add_css_class("dim-label");
        header_label.set_xalign(0.0);
        header_label.set_margin_top(12);
        header_label.set_margin_bottom(4);
        header_label.set_margin_start(12);
        header_label.set_margin_end(12);
        let header_row = gtk::ListBoxRow::new();
        header_row.set_child(Some(&header_label));
        header_row.set_selectable(false);
        header_row.set_activatable(false);
        nav_list.append(&header_row);
        group_labels.push((header_label, key, zh, en));
        for (id, nav_key) in NAV_ITEMS.iter().skip(cursor).take(count) {
            let label = gtk::Label::new(Some(&ctx.tr(nav_key)));
            label.set_xalign(0.0);
            label.set_margin_top(8);
            label.set_margin_bottom(8);
            label.set_margin_start(12);
            label.set_margin_end(12);
            let row = gtk::ListBoxRow::new();
            row.set_child(Some(&label));
            row.set_widget_name(id);
            nav_list.append(&row);
            rows.push(row);
            nav_labels.push((label, nav_key));
            cursor += 1;
        }
    }
    *ctx.nav_rows.borrow_mut() = rows;
    ctx.register(move |state| {
        for (label, nav_key) in &nav_labels {
            label.set_text(&state.tr(nav_key));
        }
        for (label, key, zh, en) in &group_labels {
            label.set_text(&state.t_or(key, zh, en));
        }
    });
    {
        let ctx_nav = ctx.clone();
        nav_list.connect_row_activated(move |_, row| {
            let id = row.widget_name();
            if let Some((name, _)) = NAV_ITEMS.iter().find(|(item, _)| *item == id.as_str()) {
                ctx_nav.navigate(name);
            }
        });
    }

    let sidebar_header = adw::HeaderBar::new();
    let sidebar_title = gtk::Label::new(Some("PolyPack"));
    sidebar_title.add_css_class("title");
    sidebar_header.set_title_widget(Some(&sidebar_title));
    let sidebar_scroll = widgets::scrolled(&nav_list, true);
    let sidebar_toolbar = adw::ToolbarView::new();
    sidebar_toolbar.add_top_bar(&sidebar_header);
    sidebar_toolbar.set_content(Some(&sidebar_scroll));
    adw::NavigationPage::new(&sidebar_toolbar, "PolyPack")
}
