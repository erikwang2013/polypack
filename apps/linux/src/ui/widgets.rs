//! 小型控件与对话框辅助：让各页面只描述自己的布局与数据绑定。

use adw::prelude::*;
use adw::{gio, gtk};
use libadwaita as adw;

use crate::ui::Ctx;

/// 可在语言切换时更新文本的静态控件。
pub trait StaticText: Clone + 'static {
    fn set_static_text(&self, text: &str);
}

impl StaticText for gtk::Label {
    fn set_static_text(&self, text: &str) {
        self.set_text(text);
    }
}

impl StaticText for gtk::Button {
    fn set_static_text(&self, text: &str) {
        self.set_label(text);
    }
}

impl StaticText for gtk::CheckButton {
    fn set_static_text(&self, text: &str) {
        self.set_label(Some(text));
    }
}

impl StaticText for gtk::ToggleButton {
    fn set_static_text(&self, text: &str) {
        self.set_label(text);
    }
}

impl StaticText for adw::PreferencesGroup {
    fn set_static_text(&self, text: &str) {
        self.set_title(text);
    }
}

impl StaticText for adw::ActionRow {
    fn set_static_text(&self, text: &str) {
        self.set_title(text);
    }
}

impl StaticText for adw::ComboRow {
    fn set_static_text(&self, text: &str) {
        self.set_title(text);
    }
}

impl StaticText for adw::SwitchRow {
    fn set_static_text(&self, text: &str) {
        self.set_title(text);
    }
}

/// 应用主题设置到 libadwaita。
pub fn apply_theme(theme: &str) {
    let scheme = match theme {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn label(text: &str) -> gtk::Label {
    gtk::Label::new(Some(text))
}

pub fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("title-1");
    label.set_xalign(0.0);
    label
}

pub fn title(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("title-2");
    label.set_xalign(0.0);
    label
}

pub fn section(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("heading");
    label.set_xalign(0.0);
    label
}

/// 可换行、可选择的普通说明文本。
pub fn wrap(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.set_selectable(true);
    label
}

/// 次要说明（变灰、可换行）。
pub fn dim(text: &str) -> gtk::Label {
    let label = wrap(text);
    label.add_css_class("dim-label");
    label
}

/// 错误文本（红色、可换行）；所有错误标签统一经过脱敏，避免宿主路径或机密值外泄。
pub fn error_label(text: &str) -> gtk::Label {
    let label = wrap(&crate::applog::scrub_text(text, None));
    label.add_css_class("error");
    label
}

pub fn scrolled(child: &impl IsA<gtk::Widget>, vexpand: bool) -> gtk::ScrolledWindow {
    let window = gtk::ScrolledWindow::new();
    window.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    window.set_child(Some(child));
    window.set_hexpand(true);
    window.set_vexpand(vexpand);
    window
}

/// 人类可读字节数；大于等于 1 KiB 时附带原始字节数。
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let value = bytes as f64;
    if value >= KIB * KIB {
        format!("{:.1} MiB ({} B)", value / (KIB * KIB), bytes)
    } else if value >= KIB {
        format!("{:.1} KiB ({} B)", value / KIB, bytes)
    } else {
        format!("{bytes} B")
    }
}

pub fn clear_box(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

pub fn clear_list(list: &gtk::ListBox) {
    list.remove_all();
}

/// 只读多行文本视图（事件流 / 详情）。
pub fn text_view(monospace: bool) -> gtk::TextView {
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_monospace(monospace);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.set_top_margin(8);
    view.set_bottom_margin(8);
    view
}

/// 可编辑多行文本视图（环境变量 / PATH 输入）。
pub fn editable_text_view(monospace: bool) -> gtk::TextView {
    let view = gtk::TextView::new();
    view.set_monospace(monospace);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.set_top_margin(8);
    view.set_bottom_margin(8);
    view
}

pub fn scrolled_text(view: &gtk::TextView, min_height: i32) -> gtk::ScrolledWindow {
    let window = gtk::ScrolledWindow::new();
    window.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    window.set_min_content_height(min_height);
    window.set_child(Some(view));
    window.add_css_class("card");
    window
}

pub fn set_buffer_text(view: &gtk::TextView, text: &str) {
    view.buffer().set_text(text);
}

/// 提示对话框（只有一个关闭按钮）。
pub fn message(parent: &impl IsA<gtk::Widget>, heading: &str, body: &str, close_label: &str) {
    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    dialog.add_response("close", close_label);
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    dialog.present(Some(parent));
}

/// 确认对话框：仅当用户点确认按钮时执行 `on_confirm`。
pub fn confirm(
    parent: &impl IsA<gtk::Widget>,
    heading: &str,
    body: &str,
    confirm_label: &str,
    cancel_label: &str,
    destructive: bool,
    on_confirm: impl FnOnce() + 'static,
) {
    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    dialog.add_response("cancel", cancel_label);
    dialog.add_response("confirm", confirm_label);
    dialog.set_response_appearance(
        "confirm",
        if destructive {
            adw::ResponseAppearance::Destructive
        } else {
            adw::ResponseAppearance::Suggested
        },
    );
    dialog.set_default_response(Some("confirm"));
    dialog.set_close_response("cancel");
    dialog.choose(Some(parent), None::<&gio::Cancellable>, move |response| {
        if response == "confirm" {
            on_confirm();
        }
    });
}

/// 用系统文件管理器打开目录。
pub fn open_directory(ctx: &Ctx, dir: &std::path::Path) {
    let file = gio::File::for_path(dir);
    let launcher = gtk::FileLauncher::new(Some(&file));
    launcher.launch(Some(&ctx.window), None::<&gio::Cancellable>, |result| {
        let _ = result;
    });
}

/// 用系统默认应用打开文件（回执 / 回执时间线）。
pub fn open_file(parent: &impl IsA<gtk::Window>, path: &std::path::Path) {
    let file = gio::File::for_path(path);
    let launcher = gtk::FileLauncher::new(Some(&file));
    launcher.launch(Some(parent), None::<&gio::Cancellable>, |result| {
        let _ = result;
    });
}

/// 错误码动作词表 → 当前语言的按钮/建议文案。
pub fn action_text(ctx: &Ctx, action: &str) -> String {
    match action {
        "retry" => ctx.tr("error.retry"),
        "open_env" => ctx.tr("error.open_env"),
        "open_project_config" | "fix_project" => ctx.tr("error.open_project_config"),
        "open_signing" => ctx.tr("error.open_signing"),
        "open_verify" => ctx.tr("nav.verify"),
        "open_publish" => ctx.tr("nav.publish"),
        "open_plugins" => ctx.tr("nav.plugins"),
        "open_targets" => ctx.tr("nav.targets"),
        "open_docs" => ctx.tr("common.open_docs"),
        "copy_diagnostic" => ctx.tr("error.copy_diagnostic"),
        other => other.to_string(),
    }
}
