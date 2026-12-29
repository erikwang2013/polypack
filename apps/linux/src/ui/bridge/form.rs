//! 桥接页四个子标签的表单控件与事件接线。

use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::ui::plugins::pick_folder;
use crate::ui::{Ctx, widgets};

use super::{BridgeShared, run};

pub(crate) struct GenerateTab {
    pub(crate) langs: Vec<(String, gtk::CheckButton)>,
    pub(crate) dry_run: gtk::CheckButton,
    pub(crate) cache: gtk::CheckButton,
    pub(crate) btn: gtk::Button,
    pub(crate) tools: gtk::Label,
}

pub(crate) struct AarTab {
    pub(crate) abis: Vec<(String, gtk::CheckButton)>,
    pub(crate) min_sdk: gtk::Entry,
    pub(crate) out: gtk::Entry,
    pub(crate) kotlin: gtk::CheckButton,
    pub(crate) profile: gtk::DropDown,
    pub(crate) no_cache: gtk::CheckButton,
    pub(crate) btn: gtk::Button,
    pub(crate) tools: gtk::Label,
}

pub(crate) struct OhosTab {
    pub(crate) abis: Vec<(String, gtk::CheckButton)>,
    pub(crate) btn: gtk::Button,
    pub(crate) tools: gtk::Label,
}

pub(crate) struct WasmTab {
    pub(crate) out: gtk::Entry,
    pub(crate) profile: gtk::DropDown,
    pub(crate) no_cache: gtk::CheckButton,
    pub(crate) btn: gtk::Button,
    pub(crate) tools: gtk::Label,
}

fn tab_root() -> gtk::Box {
    let root = widgets::vbox(8);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(4);
    root.set_margin_end(4);
    root
}

fn section(ctx: &Ctx, key: &'static str, zh: &'static str, en: &'static str) -> gtk::Label {
    let label = widgets::section("");
    ctx.bind_text_or(&label, key, zh, en);
    label
}

fn checkboxes(
    ctx: &Ctx,
    root: &gtk::Box,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    options: &[(&str, bool)],
) -> Vec<(String, gtk::CheckButton)> {
    root.append(&section(ctx, key, zh, en));
    let row = widgets::hbox(12);
    let mut out = Vec::new();
    for (id, checked) in options {
        let check = gtk::CheckButton::with_label(id);
        check.set_active(*checked);
        row.append(&check);
        out.push(((*id).to_string(), check));
    }
    root.append(&row);
    out
}

fn profile_dropdown(ctx: &Ctx, root: &gtk::Box) -> gtk::DropDown {
    root.append(&section(ctx, "bridge.profile", "profile", "Profile"));
    let dropdown = gtk::DropDown::from_strings(&["local", "ci"]);
    dropdown.set_selected(0);
    dropdown.set_halign(gtk::Align::Start);
    root.append(&dropdown);
    dropdown
}

fn entry_field(
    ctx: &Ctx,
    root: &gtk::Box,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    placeholder: &str,
) -> gtk::Entry {
    root.append(&section(ctx, key, zh, en));
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    root.append(&entry);
    entry
}

fn picker_entry(
    ctx: &Ctx,
    root: &gtk::Box,
    key: &'static str,
    zh: &'static str,
    en: &'static str,
    placeholder: &str,
) -> gtk::Entry {
    let title = ctx.t_or(key, zh, en);
    root.append(&section(ctx, key, zh, en));
    let row = widgets::hbox(6);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some(placeholder));
    let btn = gtk::Button::with_label(&ctx.tr("common.choose_folder"));
    row.append(&entry);
    row.append(&btn);
    let ctx_pick = ctx.clone();
    let entry_pick = entry.clone();
    btn.connect_clicked(move |_| pick_folder(&ctx_pick, &title, &entry_pick));
    root.append(&row);
    entry
}

pub(crate) fn build_generate(ctx: &Ctx) -> (gtk::Widget, GenerateTab) {
    let root = tab_root();
    let langs = checkboxes(
        ctx,
        &root,
        "bridge.langs",
        "绑定语言（--lang，可多选）",
        "Binding languages (--lang, multi-select)",
        &[("kotlin", true), ("swift", true), ("napi", true)],
    );
    let dry_run = gtk::CheckButton::with_label(&ctx.t_or(
        "bridge.dry_run",
        "仅打印计划（--dry-run，不落盘）",
        "Print plan only (--dry-run, writes nothing)",
    ));
    root.append(&dry_run);
    let cache = gtk::CheckButton::with_label(&ctx.t_or(
        "bridge.cache",
        "启用生成缓存（--cache）",
        "Enable generation cache (--cache)",
    ));
    root.append(&cache);
    root.append(&widgets::dim(&ctx.t_or(
        "bridge.generate_note",
        "产物落 <root>/bridge/{kotlin,swift,napi}；需至少勾选一种语言。",
        "Outputs go to <root>/bridge/{kotlin,swift,napi}; select at least one language.",
    )));
    let btn = gtk::Button::with_label(&ctx.t_or(
        "bridge.generate_action",
        "生成绑定",
        "Generate bindings",
    ));
    btn.add_css_class("suggested-action");
    btn.set_halign(gtk::Align::Start);
    root.append(&btn);
    let tools = widgets::dim("");
    root.append(&tools);
    (
        root.upcast(),
        GenerateTab {
            langs,
            dry_run,
            cache,
            btn,
            tools,
        },
    )
}

pub(crate) fn build_aar(ctx: &Ctx) -> (gtk::Widget, AarTab) {
    let root = tab_root();
    let abis = checkboxes(
        ctx,
        &root,
        "bridge.aar_abis",
        "ABI（--abi，可多选；缺省 arm64-v8a + x86_64）",
        "ABIs (--abi, multi-select; default arm64-v8a + x86_64)",
        &[
            ("arm64-v8a", true),
            ("armeabi-v7a", false),
            ("x86_64", true),
            ("x86", false),
        ],
    );
    root.append(&widgets::dim(&ctx.t_or(
        "bridge.aar_abi_note",
        "全部不勾选时使用 CLI 缺省 ABI。",
        "Leaving all unchecked uses the CLI default ABIs.",
    )));
    let min_sdk = entry_field(
        ctx,
        &root,
        "bridge.min_sdk",
        "minSdk（--min-sdk，留空 = 24）",
        "minSdk (--min-sdk, empty = 24)",
        "24",
    );
    let out = picker_entry(
        ctx,
        &root,
        "bridge.out",
        "输出路径（--out，可选）",
        "Output path (--out, optional)",
        "留空 = CLI 缺省输出路径 / empty = CLI default",
    );
    let kotlin = gtk::CheckButton::with_label(&ctx.t_or(
        "bridge.kotlin",
        "同时编译 Kotlin classes.jar（--kotlin）",
        "Also build Kotlin classes.jar (--kotlin)",
    ));
    root.append(&kotlin);
    let profile = profile_dropdown(ctx, &root);
    let no_cache = gtk::CheckButton::with_label(&ctx.t_or(
        "bridge.no_cache",
        "忽略缓存（--no-cache）",
        "Bypass cache (--no-cache)",
    ));
    root.append(&no_cache);
    let btn = gtk::Button::with_label(&ctx.t_or("bridge.aar_action", "构建 AAR", "Build AAR"));
    btn.add_css_class("suggested-action");
    btn.set_halign(gtk::Align::Start);
    root.append(&btn);
    let tools = widgets::dim("");
    root.append(&tools);
    (
        root.upcast(),
        AarTab {
            abis,
            min_sdk,
            out,
            kotlin,
            profile,
            no_cache,
            btn,
            tools,
        },
    )
}

pub(crate) fn build_ohos(ctx: &Ctx) -> (gtk::Widget, OhosTab) {
    let root = tab_root();
    let abis = checkboxes(
        ctx,
        &root,
        "bridge.ohos_abis",
        "ABI（--abi，可多选；缺省 arm64-v8a）",
        "ABIs (--abi, multi-select; default arm64-v8a)",
        &[
            ("arm64-v8a", true),
            ("armeabi-v7a", false),
            ("x86_64", false),
        ],
    );
    root.append(&widgets::dim(&ctx.t_or(
        "bridge.ohos_abi_note",
        "全部不勾选时使用 CLI 缺省 ABI。产物落 <root>/bridge/harmonyos/<abi>/。",
        "Leaving all unchecked uses the CLI default ABI. Outputs go to <root>/bridge/harmonyos/<abi>/.",
    )));
    let btn = gtk::Button::with_label(&ctx.t_or(
        "bridge.ohos_action",
        "生成 HarmonyOS NAPI 模块",
        "Build HarmonyOS NAPI modules",
    ));
    btn.add_css_class("suggested-action");
    btn.set_halign(gtk::Align::Start);
    root.append(&btn);
    let tools = widgets::dim("");
    root.append(&tools);
    (root.upcast(), OhosTab { abis, btn, tools })
}

pub(crate) fn build_wasm(ctx: &Ctx) -> (gtk::Widget, WasmTab) {
    let root = tab_root();
    let out = picker_entry(
        ctx,
        &root,
        "bridge.wasm_out",
        "输出目录（--out，留空 = <root>/bridge/wasm-bindgen/）",
        "Output dir (--out, empty = <root>/bridge/wasm-bindgen/)",
        "留空 = <root>/bridge/wasm-bindgen/ / empty = CLI default",
    );
    let profile = profile_dropdown(ctx, &root);
    let no_cache = gtk::CheckButton::with_label(&ctx.t_or(
        "bridge.no_cache",
        "忽略缓存（--no-cache）",
        "Bypass cache (--no-cache)",
    ));
    root.append(&no_cache);
    let btn = gtk::Button::with_label(&ctx.t_or(
        "bridge.wasm_action",
        "生成 wasm 出口",
        "Build wasm output",
    ));
    btn.add_css_class("suggested-action");
    btn.set_halign(gtk::Align::Start);
    root.append(&btn);
    let tools = widgets::dim("");
    root.append(&tools);
    (
        root.upcast(),
        WasmTab {
            out,
            profile,
            no_cache,
            btn,
            tools,
        },
    )
}

pub(crate) fn wire(shared: &Rc<BridgeShared>) {
    let page = &shared.page;
    for (btn, tab) in [
        (&page.generate.btn, super::BridgeTab::Generate),
        (&page.aar.btn, super::BridgeTab::Aar),
        (&page.ohos.btn, super::BridgeTab::Ohos),
        (&page.wasm.btn, super::BridgeTab::Wasm),
    ] {
        let shared = shared.clone();
        btn.connect_clicked(move |_| run::start(shared.clone(), tab));
    }
    let shared = shared.clone();
    page.cancel_btn
        .connect_clicked(move |_| run::cancel(&shared));
}
