//! 主题色行：十六进制输入 + 原生取色器 + 色块预览。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::project_edit::{DEFAULT_THEME_COLOR, FieldId, ProjectDoc, normalize_hex_color};
use crate::ui::project_form::{FormView, reset_button};
use crate::ui::widgets;

impl FormView {
    pub(crate) fn theme_color_row(&self, group: &adw::PreferencesGroup, doc: &ProjectDoc) {
        let ctx = &self.editor.ctx;
        let row = adw::ActionRow::new();
        row.set_title(&ctx.t_or("project.form.theme_color", "主题色", "Theme color"));
        row.set_subtitle(&ctx.t_or(
            "project.form.theme_color_desc",
            "十六进制颜色（[ui].theme_color），可用取色器或直接输入 #RRGGBB；留空恢复默认。",
            "Hex color ([ui].theme_color); pick or type #RRGGBB; empty restores the default.",
        ));
        row.set_subtitle_lines(0);
        let initial = doc
            .ui_theme_color()
            .unwrap_or_else(|| DEFAULT_THEME_COLOR.to_string());
        let entry = gtk::Entry::new();
        entry.set_text(&initial);
        entry.set_width_chars(10);
        let dialog = gtk::ColorDialog::new();
        dialog.set_with_alpha(false);
        let swatch = gtk::ColorDialogButton::new(Some(dialog));
        swatch.set_rgba(&rgba_from_hex(&initial));
        let reset_btn = reset_button(ctx);
        let suffix = widgets::hbox(6);
        suffix.set_valign(gtk::Align::Center);
        suffix.append(&entry);
        suffix.append(&swatch);
        suffix.append(&reset_btn);
        row.add_suffix(&suffix);
        self.add_row(group, &row);
        self.register_focus(FieldId::ThemeColor, &entry);

        let form = self.clone();
        let swatch_cb = swatch.clone();
        entry.connect_changed(move |entry| {
            if form.suppress.get() {
                return;
            }
            let text = entry.text();
            let trimmed = text.trim();
            if trimmed.is_empty() {
                form.apply_entry(entry, |doc| doc.set_ui_theme_color(""));
                form.suppress.set(true);
                swatch_cb.set_rgba(&rgba_from_hex(DEFAULT_THEME_COLOR));
                form.suppress.set(false);
                return;
            }
            match normalize_hex_color(trimmed) {
                Some(hex) => {
                    form.apply_entry(entry, |doc| doc.set_ui_theme_color(&hex));
                    form.suppress.set(true);
                    swatch_cb.set_rgba(&rgba_from_hex(&hex));
                    form.suppress.set(false);
                }
                None => {
                    entry.add_css_class("error");
                    form.editor.set_form_error(&form.editor.ctx.t_or(
                        "project.form.bad_color",
                        "颜色格式应为 #RRGGBB 或 #RGB",
                        "Color must be #RRGGBB or #RGB",
                    ));
                }
            }
        });
        let form = self.clone();
        let entry_cb = entry.clone();
        swatch.connect_rgba_notify(move |button| {
            if form.suppress.get() {
                return;
            }
            let hex = hex_from_rgba(&button.rgba());
            form.set_entry_text(&entry_cb, &hex);
            form.apply_entry(&entry_cb, |doc| doc.set_ui_theme_color(&hex));
        });
        let form = self.clone();
        let entry_cb = entry.clone();
        let swatch_cb = swatch.clone();
        reset_btn.connect_clicked(move |_| {
            if form.suppress.get() {
                return;
            }
            form.set_entry_text(&entry_cb, DEFAULT_THEME_COLOR);
            form.suppress.set(true);
            swatch_cb.set_rgba(&rgba_from_hex(DEFAULT_THEME_COLOR));
            form.suppress.set(false);
            form.apply_entry(&entry_cb, |doc| doc.set_ui_theme_color(DEFAULT_THEME_COLOR));
        });
    }
}

fn rgba_from_hex(hex: &str) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::parse(hex)
        .unwrap_or_else(|_| gtk::gdk::RGBA::parse(DEFAULT_THEME_COLOR).expect("默认颜色可解析"))
}

fn hex_from_rgba(color: &gtk::gdk::RGBA) -> String {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(color.red()),
        channel(color.green()),
        channel(color.blue())
    )
}
