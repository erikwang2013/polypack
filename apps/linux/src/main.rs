//! PolyPack Linux 原生客户端入口：GTK 仅在这里初始化。

use adw::prelude::*;
use libadwaita as adw;
use std::cell::OnceCell;

fn main() -> adw::glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("com.polypack.app")
        .flags(adw::gio::ApplicationFlags::empty())
        .build();
    let window = OnceCell::new();
    app.connect_activate(move |app| {
        polypack_gui_gtk::ui::activate(app, &window);
    });
    app.run()
}
