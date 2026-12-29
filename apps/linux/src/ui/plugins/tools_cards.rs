//! 「新建 / 检查 / 摘要」结果卡片渲染。

use std::path::Path;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::plugins::{PluginCheckReport, PluginDigestReport, PluginNewReport};
use crate::ui::{Ctx, widgets};

use super::{ToolKind, cards};

pub(crate) fn open_dir_button(ctx: &Ctx, dir: &Path) -> gtk::Button {
    let btn = gtk::Button::with_label(&ctx.t_or("plugins.open_dir", "打开目录", "Open directory"));
    let ctx = ctx.clone();
    let dir = dir.to_path_buf();
    btn.connect_clicked(move |_| widgets::open_directory(&ctx, &dir));
    btn
}

pub(crate) fn append_new_report(ctx: &Ctx, box_: &gtk::Box, report: &PluginNewReport) {
    let card = cards::card_box();
    card.append(&widgets::title(&format!(
        "{} {}",
        ctx.t_or("plugins.new_done", "已新建插件", "Plugin created"),
        report.id
    )));
    cards::kv(
        &card,
        ctx,
        "plugins.field_dir",
        "目录",
        "Directory",
        &report.dir,
    );
    if !report.files.is_empty() {
        card.append(&widgets::section(&ctx.t_or(
            "plugins.files",
            "生成的文件",
            "Created files",
        )));
        for file in &report.files {
            card.append(&cards::wrap_word(&format!("- {file}")));
        }
    }
    card.append(&open_dir_button(ctx, Path::new(&report.dir)));
    box_.append(&card);
}

pub(crate) fn append_check_report(ctx: &Ctx, box_: &gtk::Box, report: &PluginCheckReport) {
    let zh = ctx.state.borrow().lang() != "en";
    let card = cards::card_box();
    card.append(&widgets::title(&ctx.t_or(
        "plugins.check_result",
        "检查结果",
        "Check result",
    )));
    cards::kv(
        &card,
        ctx,
        "plugins.field_dir",
        "目录",
        "Directory",
        &report.dir,
    );
    let yes_no = |ok: bool| {
        if ok {
            if zh { "通过" } else { "ok" }
        } else if zh {
            "未通过"
        } else {
            "failed"
        }
    };
    cards::kv(
        &card,
        ctx,
        "plugins.check_files",
        "脚手架文件",
        "Scaffold files",
        yes_no(report.files_ok),
    );
    cards::kv(
        &card,
        ctx,
        "plugins.check_wit",
        "WIT 同步",
        "WIT synced",
        yes_no(report.wit_synced),
    );
    let artifact = if report.artifact {
        if zh { "存在" } else { "present" }
    } else if zh {
        "未找到（警告）"
    } else {
        "missing (warning)"
    };
    cards::kv(
        &card,
        ctx,
        "plugins.check_artifact",
        "dist/plugin.wasm",
        "dist/plugin.wasm",
        artifact,
    );
    if let Some(digest) = &report.digest {
        cards::kv(&card, ctx, "plugins.field_sri", "摘要", "Digest", digest);
        card.append(&cards::copy_button(
            ctx,
            digest.clone(),
            "plugins.copy_digest",
            "复制摘要",
            "Copy digest",
        ));
    }
    if !report.artifact {
        card.append(&widgets::dim(&ctx.t_or(
            "plugins.check_no_wasm_note",
            "未找到 dist/plugin.wasm 只是警告，不算失败；构建后可用「计算摘要」生成 blake3 摘要。",
            "Missing dist/plugin.wasm is only a warning, not a failure; build then use Digest to compute the blake3 digest.",
        )));
    }
    box_.append(&card);
}

pub(crate) fn append_digest_report(ctx: &Ctx, box_: &gtk::Box, report: &PluginDigestReport) {
    let card = cards::card_box();
    card.append(&widgets::title(&ctx.t_or(
        "plugins.digest_result",
        "摘要结果",
        "Digest result",
    )));
    cards::kv(
        &card,
        ctx,
        "plugins.field_path",
        "文件",
        "File",
        &report.path,
    );
    cards::kv(
        &card,
        ctx,
        "plugins.field_sri",
        "摘要",
        "Digest",
        &report.digest,
    );
    card.append(&cards::copy_button(
        ctx,
        report.digest.clone(),
        "plugins.copy_digest",
        "复制摘要",
        "Copy digest",
    ));
    box_.append(&card);
}

pub(crate) fn fallback_title(kind: ToolKind) -> (&'static str, &'static str) {
    match kind {
        ToolKind::New => ("新建插件失败", "New plugin failed"),
        ToolKind::Check => ("插件工程检查失败", "Plugin project check failed"),
        ToolKind::Digest => ("计算摘要失败", "Digest failed"),
    }
}
