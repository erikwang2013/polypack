//! 「已装插件」页：项目 `[[plugins]]` 列表（授权/安全编辑、移除）与本地索引已安装列表（启用）。

use std::path::Path;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{
    Grants, InstalledListing, InstalledPlugin, PluginConfigEntry, effective_state_dir,
    grants_summary, read_installed, read_plugins, relative_to_root, security_summary,
};
use crate::ui::{AppState, Ctx, widgets};

use super::{PluginsShared, cards, dialogs};

pub(crate) struct ProjectPage {
    pub(crate) refresh_btn: gtk::Button,
    pub(crate) need_project: gtk::Label,
    pub(crate) notice: gtk::Label,
    pub(crate) state_info: gtk::Label,
    pub(crate) warnings: gtk::Box,
    pub(crate) list_box: gtk::Box,
    pub(crate) empty_projects: gtk::Label,
    pub(crate) installed_box: gtk::Box,
    pub(crate) empty_installed: gtk::Label,
}

pub(crate) fn build_tab(ctx: &Ctx) -> (gtk::Widget, ProjectPage) {
    let root = widgets::vbox(10);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(4);
    root.set_margin_end(4);

    let refresh_btn = gtk::Button::with_label(&ctx.tr("common.refresh"));
    refresh_btn.set_halign(gtk::Align::Start);
    root.append(&refresh_btn);

    let need_project = widgets::dim("");
    root.append(&need_project);
    let notice = widgets::wrap("");
    notice.set_visible(false);
    root.append(&notice);
    let state_info = widgets::dim("");
    root.append(&state_info);
    let warnings = widgets::vbox(4);
    root.append(&warnings);

    let project_title = widgets::section("");
    ctx.bind_text_or(
        &project_title,
        "plugins.project_section",
        "项目插件（polypack.toml [[plugins]]）",
        "Project plugins (polypack.toml [[plugins]])",
    );
    root.append(&project_title);
    let empty_projects = widgets::dim("");
    ctx.bind_text_or(
        &empty_projects,
        "plugins.empty",
        "尚未在项目中声明插件（[[plugins]] 为空）。",
        "No plugins declared in the project ([[plugins]] is empty).",
    );
    root.append(&empty_projects);
    let list_box = widgets::vbox(6);
    root.append(&list_box);

    let installed_title = widgets::section("");
    ctx.bind_text_or(
        &installed_title,
        "plugins.installed_section",
        "本地索引已安装（只验签落盘，不执行）",
        "Installed from local index (verified and stored, not executed)",
    );
    root.append(&installed_title);
    let empty_installed = widgets::dim("");
    ctx.bind_text_or(
        &empty_installed,
        "plugins.installed_empty",
        "本地状态目录中没有待启用的已安装插件。",
        "No pending installed plugins in the local state directory.",
    );
    root.append(&empty_installed);
    let installed_box = widgets::vbox(6);
    root.append(&installed_box);

    let scrolled = widgets::scrolled(&root, true);
    let page = ProjectPage {
        refresh_btn,
        need_project,
        notice,
        state_info,
        warnings,
        list_box,
        empty_projects,
        installed_box,
        empty_installed,
    };
    (scrolled.upcast(), page)
}

pub(crate) fn wire(shared: &Rc<PluginsShared>) {
    let btn = shared.page.project.refresh_btn.clone();
    let shared = shared.clone();
    btn.connect_clicked(move |_| shared.ctx.refresh());
}

pub(super) fn show_dir(root: Option<&Path>, path: &Path) -> String {
    match root {
        Some(root) => relative_to_root(root, path),
        None => path.display().to_string(),
    }
}

fn short_digest(digest: &str) -> String {
    if digest.chars().count() <= 16 {
        digest.to_string()
    } else {
        format!("{}…", digest.chars().take(16).collect::<String>())
    }
}

fn state_info_text(lang: &str, dir: &Path, listing: &InstalledListing) -> String {
    let zh = lang != "en";
    if let Some(err) = &listing.state_error {
        return format!(
            "{}: {} · {err}",
            if zh { "状态目录" } else { "State dir" },
            dir.display()
        );
    }
    let Some(state) = &listing.state else {
        return format!(
            "{}: {} · {}",
            if zh { "状态目录" } else { "State dir" },
            dir.display(),
            if zh {
                "尚无 state.json（未从此目录安装过索引插件）"
            } else {
                "no state.json yet (no index plugins installed from this dir)"
            }
        );
    };
    let mut parts = vec![
        format!(
            "{}: {}",
            if zh { "状态目录" } else { "State dir" },
            dir.display()
        ),
        format!(
            "{} {}",
            if zh { "索引序号" } else { "index seq" },
            state.index_sequence
        ),
        format!(
            "{} {}",
            if zh {
                "吊销序号"
            } else {
                "revocations seq"
            },
            state.revocations_sequence
        ),
    ];
    if !state.index_digest.is_empty() {
        parts.push(format!(
            "index digest {}",
            short_digest(&state.index_digest)
        ));
    }
    if !state.revocations_digest.is_empty() {
        parts.push(format!(
            "revocations digest {}",
            short_digest(&state.revocations_digest)
        ));
    }
    parts.join(" · ")
}

pub(super) fn publisher_text(plugin: &InstalledPlugin) -> Option<String> {
    if plugin.publisher.is_empty() && plugin.publisher_name.is_empty() {
        return None;
    }
    if plugin.publisher_name.is_empty() {
        Some(plugin.publisher.clone())
    } else if plugin.publisher.is_empty() {
        Some(plugin.publisher_name.clone())
    } else {
        Some(format!("{} ({})", plugin.publisher_name, plugin.publisher))
    }
}

fn sri_status(
    entry: &PluginConfigEntry,
    matching: Option<&InstalledPlugin>,
    listing: &InstalledListing,
    lang: &str,
) -> String {
    let zh = lang != "en";
    match &entry.sri {
        Some(sri) => {
            if matching.is_some_and(|plugin| plugin.sri == *sri) {
                if zh {
                    format!("{sri}（与本地已安装条目一致）")
                } else {
                    format!("{sri} (matches installed entry)")
                }
            } else if let Some(other) = listing
                .plugins
                .iter()
                .find(|plugin| plugin.id == entry.id && plugin.sri != *sri)
            {
                if zh {
                    format!("{sri}（与已安装摘要不一致：{}）", other.sri)
                } else {
                    format!("{sri} (differs from installed digest: {})", other.sri)
                }
            } else if zh {
                format!("{sri}（已声明；状态目录中未找到对应安装记录）")
            } else {
                format!("{sri} (declared; no matching installed record in state dir)")
            }
        }
        None => {
            if zh {
                "未声明 sri（可用「摘要」工具生成后写入）".to_string()
            } else {
                "No sri declared (generate one with the Digest tool)".to_string()
            }
        }
    }
}

fn append_grant_lines(card: &gtk::Box, ctx: &Ctx, grants: &Grants) {
    let lines = [
        (
            "plugins.grant_read",
            "只读目录",
            "Read-only dirs",
            &grants.fs_read,
        ),
        (
            "plugins.grant_write",
            "可写目录",
            "Writable dirs",
            &grants.fs_write,
        ),
        (
            "plugins.grant_net",
            "允许域名",
            "Allowed domains",
            &grants.net,
        ),
    ];
    for (key, zh, en, items) in lines {
        if !items.is_empty() {
            card.append(&cards::wrap_word(&format!(
                "{}: {}",
                ctx.t_or(key, zh, en),
                items.join(", ")
            )));
        }
    }
}

fn entry_card(
    shared: &Rc<PluginsShared>,
    lang: &str,
    entry: &PluginConfigEntry,
    listing: &InstalledListing,
    root: Option<&Path>,
    busy: bool,
) -> gtk::Box {
    let ctx = &shared.ctx;
    let zh = lang != "en";
    let matching = entry
        .sri
        .as_deref()
        .and_then(|sri| {
            listing
                .plugins
                .iter()
                .find(|plugin| plugin.id == entry.id && plugin.sri == sri)
        })
        .or_else(|| listing.plugins.iter().find(|plugin| plugin.id == entry.id));
    let card = cards::card_box();
    let mut title = entry.id.clone();
    if let Some(plugin) = matching
        && !plugin.version.is_empty()
    {
        title.push_str(&format!(" {}", plugin.version));
    }
    if let Some(plugin) = matching
        && !plugin.name.is_empty()
    {
        title.push_str(&format!(" · {}", plugin.name));
    }
    card.append(&widgets::title(&title));
    cards::kv(
        &card,
        ctx,
        "plugins.field_path",
        "路径",
        "Path",
        &entry.path,
    );
    if let Some(text) = matching.and_then(publisher_text) {
        cards::kv(
            &card,
            ctx,
            "plugins.field_publisher",
            "发布者",
            "Publisher",
            &text,
        );
    }
    cards::kv(
        &card,
        ctx,
        "plugins.field_sri",
        "摘要",
        "Digest",
        &sri_status(entry, matching, listing, lang),
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_security",
        "签名/信任根",
        "Signature/trust root",
        &security_summary(entry, lang),
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_grants",
        "授权",
        "Grants",
        &grants_summary(&entry.grants, lang),
    );
    append_grant_lines(&card, ctx, &entry.grants);
    if let Some(plugin) = matching {
        let dir = show_dir(root, plugin.install_dir());
        let mut text = if zh {
            format!("已安装: {dir} · 验签后落盘，不执行")
        } else {
            format!("Installed: {dir} · verified and stored, not executed")
        };
        if !plugin.status.is_empty() {
            text.push_str(&format!(" · status {}", plugin.status));
        }
        if let Some(state) = &listing.state {
            text.push_str(&format!(
                " · {} {}",
                if zh { "索引序号" } else { "index seq" },
                state.index_sequence
            ));
        }
        cards::kv(
            &card,
            ctx,
            "plugins.field_installed",
            "本地安装",
            "Local install",
            &text,
        );
    } else {
        card.append(&widgets::dim(if zh {
            "状态目录中没有该插件的安装记录；可到「从签名索引安装」安装后再启用。"
        } else {
            "No installed record for this plugin in the state dir; install it under “Install from signed index” first."
        }));
    }

    let buttons = widgets::hbox(8);
    let edit = gtk::Button::with_label(&ctx.t_or("plugins.edit_grants", "编辑授权", "Edit grants"));
    let security =
        gtk::Button::with_label(&ctx.t_or("plugins.edit_security", "安全字段", "Security fields"));
    let remove = gtk::Button::with_label(&ctx.tr("plugins.remove"));
    for btn in [&edit, &security, &remove] {
        btn.set_sensitive(!busy);
        buttons.append(btn);
    }
    {
        let shared = shared.clone();
        let entry = entry.clone();
        edit.connect_clicked(move |_| dialogs::open_grants(&shared, &entry));
    }
    {
        let shared = shared.clone();
        let entry = entry.clone();
        security.connect_clicked(move |_| dialogs::open_security(&shared, &entry));
    }
    {
        let shared = shared.clone();
        let entry = entry.clone();
        remove.connect_clicked(move |_| dialogs::confirm_remove(&shared, &entry));
    }
    card.append(&buttons);
    card
}

pub(crate) fn render(shared: &Rc<PluginsShared>, state: &AppState) {
    let lang = state.lang().to_string();
    let page = &shared.page.project;
    let has_project = state.project.is_some();
    page.need_project.set_visible(!has_project);
    page.need_project.set_text(&state.t_or(
        "plugins.need_project_body",
        "请先在顶部打开工程（选择包含 polypack.toml 的目录），再管理项目插件。",
        "Open a project (the folder containing polypack.toml) from the top bar to manage project plugins.",
    ));

    match shared.edit_state.borrow().notice.clone() {
        Some(notice) => {
            page.notice.set_visible(true);
            page.notice
                .set_text(&crate::ui::diagnostics::scrub(&shared.ctx, &notice.message));
            page.notice.remove_css_class("error");
            page.notice.remove_css_class("dim-label");
            page.notice
                .add_css_class(if notice.error { "error" } else { "dim-label" });
        }
        None => {
            page.notice.set_visible(false);
            page.notice.set_text("");
        }
    }

    let root = state.project.as_ref().map(|project| project.root.clone());
    let state_text = shared.page.install.state_entry.text().to_string();
    let state_dir = effective_state_dir(root.as_deref(), &state_text);
    let listing = read_installed(&state_dir);
    page.state_info
        .set_text(&state_info_text(&lang, &state_dir, &listing));
    widgets::clear_box(&page.warnings);
    for warning in &listing.warnings {
        let warning = crate::ui::diagnostics::scrub(&shared.ctx, warning);
        page.warnings
            .append(&widgets::wrap(&format!("- {warning}")));
    }

    let (entries, config_error) = match &state.project {
        Some(project) => match read_plugins(&project.config_path) {
            Ok(entries) => (entries, None),
            Err(err) => (Vec::new(), Some(err)),
        },
        None => (Vec::new(), None),
    };
    widgets::clear_box(&page.list_box);
    if let Some(err) = &config_error {
        page.list_box.append(&widgets::error_label(err));
    }
    page.empty_projects
        .set_visible(has_project && config_error.is_none() && entries.is_empty());
    let busy = shared.edit_state.borrow().saving || state.project_save.saving();
    for entry in &entries {
        page.list_box.append(&entry_card(
            shared,
            &lang,
            entry,
            &listing,
            root.as_deref(),
            busy,
        ));
    }

    widgets::clear_box(&page.installed_box);
    let pending: Vec<&InstalledPlugin> = listing
        .plugins
        .iter()
        .filter(|plugin| !entries.iter().any(|entry| entry.id == plugin.id))
        .collect();
    page.empty_installed.set_visible(pending.is_empty());
    for plugin in pending {
        page.installed_box.append(&cards::installed_card(
            shared,
            &lang,
            plugin,
            root.as_deref(),
            busy,
        ));
    }
}
