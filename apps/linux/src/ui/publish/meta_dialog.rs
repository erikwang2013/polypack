//! 材料编辑器对话框的构建与静态辅助（规则文案、截图去重命名、CLI 材料校验结果解析）。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::publish::{DEFAULT_LOCALE, Platform, finish_publish, parse_publish_events};
use crate::sidecar::SidecarOutput;
use crate::ui::{Ctx, diagnostics, widgets};

use super::meta::Meta;

fn labeled(label_text: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let box_ = widgets::vbox(3);
    box_.append(&widgets::label(label_text));
    box_.append(widget);
    box_
}

fn labeled_counter(
    label_text: &str,
    widget: &impl IsA<gtk::Widget>,
    counter: &gtk::Label,
) -> gtk::Box {
    let box_ = widgets::vbox(3);
    let row = widgets::hbox(8);
    let label = widgets::label(label_text);
    label.set_hexpand(true);
    row.append(&label);
    row.append(counter);
    box_.append(&row);
    box_.append(widget);
    box_
}

pub(super) fn rules_text(platform: Platform, zh: bool) -> String {
    let r = platform.rules();
    let ext = r.screenshot_extensions.join("/");
    if zh {
        format!(
            "{} 规则：title {}–{} · short_description {}–{} · full_description {}–{} · keywords {}–{} 项（每项 {}–{}）· screenshots {}–{}（{ext}）· URL 需 http(s)；CJK/全角计 2",
            platform.id(),
            r.title.0,
            r.title.1,
            r.short_description.0,
            r.short_description.1,
            r.full_description.0,
            r.full_description.1,
            r.keyword_items.0,
            r.keyword_items.1,
            r.keyword_units.0,
            r.keyword_units.1,
            r.screenshots_min,
            r.screenshots_max,
        )
    } else {
        format!(
            "{} rules: title {}–{} · short_description {}–{} · full_description {}–{} · keywords {}–{} items ({}–{} each) · screenshots {}–{} ({ext}) · URLs must be http(s); CJK/full-width count 2",
            platform.id(),
            r.title.0,
            r.title.1,
            r.short_description.0,
            r.short_description.1,
            r.full_description.0,
            r.full_description.1,
            r.keyword_items.0,
            r.keyword_items.1,
            r.keyword_units.0,
            r.keyword_units.1,
            r.screenshots_min,
            r.screenshots_max,
        )
    }
}

pub(super) fn check_result(ctx: &Ctx, output: &SidecarOutput) -> (bool, String) {
    let parsed = parse_publish_events(&output.events);
    let finished = finish_publish(
        &output.events,
        output.success,
        false,
        output.code,
        &output.stderr,
    );
    if let Some(check) = &parsed.metadata_check {
        if check.ok {
            return (
                true,
                format!(
                    "{} (locales: {})",
                    ctx.t_or(
                        "publish.metadata_check_ok",
                        "材料校验通过",
                        "Materials check passed"
                    ),
                    check.locales.join(", ")
                ),
            );
        }
        let mut lines = vec![format!(
            "{} ({})",
            ctx.t_or(
                "publish.metadata_check_fail",
                "材料校验未通过",
                "Materials check failed"
            ),
            check.violations.len()
        )];
        for violation in &check.violations {
            lines.push(format!(
                "[{}] {}: {} ({})",
                violation.locale,
                violation.field,
                diagnostics::scrub(ctx, &violation.message),
                violation.code
            ));
        }
        return (false, lines.join("\n"));
    }
    if let Some(failure) = &finished.failure {
        let mut lines = Vec::new();
        if let Some(code) = &failure.code {
            lines.push(code.clone());
        }
        if !failure.message.trim().is_empty() {
            lines.push(diagnostics::scrub(ctx, &failure.message));
        }
        if let Some(hint) = &failure.hint
            && !hint.trim().is_empty()
        {
            lines.push(format!(
                "{}: {}",
                ctx.tr("error.hint"),
                diagnostics::scrub(ctx, hint)
            ));
        }
        if lines.is_empty() {
            lines.push(diagnostics::scrub(ctx, output.stderr.trim()));
        }
        return (false, lines.join("\n"));
    }
    (
        true,
        ctx.t_or(
            "publish.metadata_check_ok",
            "材料校验通过",
            "Materials check passed",
        ),
    )
}

pub(crate) fn open(
    ctx: &Ctx,
    config_path: PathBuf,
    metadata_root: PathBuf,
    initial_platform: Platform,
    initial_locale: String,
    on_saved: Rc<dyn Fn(String)>,
) {
    let zh = ctx.state.borrow().lang() == "zh";
    let text = |zh_text: &'static str, en_text: &'static str| -> String {
        if zh {
            zh_text.to_string()
        } else {
            en_text.to_string()
        }
    };
    let content = widgets::vbox(10);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let heading = ctx.t_or(
        "publish.metadata_editor",
        "编辑商店材料",
        "Edit store materials",
    );
    content.append(&widgets::title(&heading));

    let top = widgets::hbox(8);
    let platform_dd = gtk::DropDown::from_strings(&["wechat", "alipay"]);
    platform_dd.set_selected(match initial_platform {
        Platform::Wechat => 0,
        Platform::Alipay => 1,
    });
    let locale_dd = gtk::DropDown::from_strings(&[DEFAULT_LOCALE]);
    locale_dd.set_hexpand(true);
    top.append(&platform_dd);
    top.append(&locale_dd);
    content.append(&top);
    let rules_label = widgets::dim("");
    content.append(&rules_label);
    let fallback_label = widgets::wrap("");
    fallback_label.add_css_class("warning");
    fallback_label.set_visible(false);
    content.append(&fallback_label);

    let title_entry = gtk::Entry::new();
    let title_counter = widgets::dim("");
    content.append(&labeled_counter(
        &text("标题 title", "Title"),
        &title_entry,
        &title_counter,
    ));
    let short_entry = gtk::Entry::new();
    let short_counter = widgets::dim("");
    content.append(&labeled_counter(
        &text("简介 short_description", "Short description"),
        &short_entry,
        &short_counter,
    ));
    let full_view = widgets::editable_text_view(false);
    let full_counter = widgets::dim("");
    let full_scroll = widgets::scrolled_text(&full_view, 90);
    content.append(&labeled_counter(
        &text("完整描述 full_description", "Full description"),
        &full_scroll,
        &full_counter,
    ));
    let keywords_entry = gtk::Entry::new();
    let keywords_counter = widgets::dim("");
    content.append(&labeled_counter(
        &text("关键词 keywords（逗号分隔）", "Keywords (comma separated)"),
        &keywords_entry,
        &keywords_counter,
    ));

    let shots_header = widgets::hbox(8);
    let shots_label = widgets::label(&text(
        "截图 screenshots（相对平台目录；外部文件会复制到 screenshots/）",
        "Screenshots (relative to platform dir; external files are copied into screenshots/)",
    ));
    shots_label.set_hexpand(true);
    let shots_count = widgets::dim("");
    let add_shot_btn = gtk::Button::with_label(&text("添加截图…", "Add screenshot…"));
    shots_header.append(&shots_label);
    shots_header.append(&shots_count);
    shots_header.append(&add_shot_btn);
    content.append(&shots_header);
    let screenshots_box = widgets::vbox(4);
    content.append(&screenshots_box);

    let privacy_entry = gtk::Entry::new();
    content.append(&labeled("privacy_url", &privacy_entry));
    let support_entry = gtk::Entry::new();
    content.append(&labeled("support_url", &support_entry));

    let violations_label = widgets::wrap("");
    violations_label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    content.append(&violations_label);
    let message = widgets::wrap("");
    message.set_visible(false);
    content.append(&message);

    let buttons = widgets::hbox(8);
    buttons.set_halign(gtk::Align::End);
    let check_btn = gtk::Button::with_label(&ctx.t_or(
        "publish.check_metadata",
        "只校验材料",
        "Check materials only",
    ));
    let close_btn = gtk::Button::with_label(&ctx.tr("common.close"));
    close_btn.add_css_class("flat");
    let save_btn = gtk::Button::with_label(&ctx.tr("common.save"));
    save_btn.add_css_class("suggested");
    buttons.append(&check_btn);
    buttons.append(&close_btn);
    buttons.append(&save_btn);
    content.append(&buttons);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(360);
    scroll.set_max_content_height(560);
    scroll.set_propagate_natural_height(true);
    scroll.set_child(Some(&content));
    let dialog = adw::Dialog::builder()
        .title(&heading)
        .content_width(600)
        .child(&scroll)
        .build();

    let meta = Meta {
        ctx: ctx.clone(),
        zh,
        config_path,
        root: metadata_root,
        platform: Rc::new(Cell::new(initial_platform)),
        locale: Rc::new(RefCell::new(initial_locale)),
        screenshots: Rc::new(RefCell::new(Vec::new())),
        platform_dd: platform_dd.clone(),
        locale_dd: locale_dd.clone(),
        rendered_locales: Rc::new(RefCell::new(Vec::new())),
        title_entry: title_entry.clone(),
        short_entry: short_entry.clone(),
        full_view: full_view.clone(),
        keywords_entry: keywords_entry.clone(),
        privacy_entry: privacy_entry.clone(),
        support_entry: support_entry.clone(),
        screenshots_box,
        screenshots_count: shots_count,
        title_counter,
        short_counter,
        full_counter,
        keywords_counter,
        rules_label,
        violations_label,
        fallback_label,
        message,
        check_btn: check_btn.clone(),
        save_btn: save_btn.clone(),
        add_shot_btn: add_shot_btn.clone(),
        blocked: Rc::new(Cell::new(false)),
        suppress: Rc::new(Cell::new(false)),
        on_saved,
    };

    {
        let meta = meta.clone();
        platform_dd.connect_selected_notify(move |_| {
            if !meta.suppress.get() {
                meta.on_platform_changed();
            }
        });
    }
    {
        let meta = meta.clone();
        locale_dd.connect_selected_notify(move |_| {
            if !meta.suppress.get() {
                meta.on_locale_changed();
            }
        });
    }
    for entry in [
        title_entry,
        short_entry.clone(),
        keywords_entry,
        privacy_entry,
        support_entry,
    ] {
        let meta = meta.clone();
        entry.connect_changed(move |_| {
            if !meta.suppress.get() {
                meta.update_live();
            }
        });
    }
    {
        let meta = meta.clone();
        full_view.buffer().connect_changed(move |_| {
            if !meta.suppress.get() {
                meta.update_live();
            }
        });
    }
    {
        let meta = meta.clone();
        add_shot_btn.connect_clicked(move |_| meta.pick_screenshot());
    }
    {
        let meta = meta.clone();
        save_btn.connect_clicked(move |_| meta.save_clicked());
    }
    {
        let meta = meta.clone();
        check_btn.connect_clicked(move |_| meta.check_clicked());
    }
    {
        let weak = dialog.downgrade();
        close_btn.connect_clicked(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.close();
            }
        });
    }

    meta.rebuild_locale_choices(None);
    meta.load_locale();
    dialog.present(Some(&ctx.window));
}
