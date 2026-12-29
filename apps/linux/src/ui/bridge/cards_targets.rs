//! 桥接页目标产物卡片：Android AAR / HarmonyOS NAPI / wasm 出口。

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::bridge::{BridgeAar, BridgeOhos, BridgeWasm};
use crate::ui::{Ctx, widgets};

use super::cards::{
    append_failure, append_warnings, card_box, generated_card, join_path, kv, missing_event,
    path_row, plan_card,
};
use super::{BridgeOutcome, BridgeTab};

pub(super) fn aar_card(ctx: &Ctx, box_: &gtk::Box, aar: &BridgeAar) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "bridge.aar_title",
        "Android AAR",
        "Android AAR",
    )));
    kv(&card, ctx, "bridge.schema", "schema", "Schema", &aar.schema);
    let cached = if aar.cached {
        ctx.t_or("bridge.cached_hit", "是（缓存命中）", "Yes (cache hit)")
    } else {
        ctx.t_or("bridge.cached_miss", "否（新构建）", "No (fresh build)")
    };
    kv(
        &card,
        ctx,
        "bridge.cached",
        "缓存命中",
        "Cache hit",
        &cached,
    );
    kv(
        &card,
        ctx,
        "bridge.cache_key",
        "缓存键",
        "Cache key",
        aar.key.as_deref().unwrap_or(""),
    );
    kv(&card, ctx, "bridge.abi", "ABI", "ABIs", &aar.abi.join(", "));
    if let Some(bytes) = aar.bytes {
        kv(
            &card,
            ctx,
            "bridge.bytes",
            "大小",
            "Size",
            &widgets::format_bytes(bytes),
        );
    }
    if let Some(jar) = &aar.classes_jar {
        kv(
            &card,
            ctx,
            "bridge.classes_jar",
            "classes.jar",
            "classes.jar",
            jar,
        );
        path_row(&card, ctx, "bridge.open_folder", jar, false);
    }
    kv(
        &card,
        ctx,
        "bridge.aar_path",
        "AAR 路径",
        "AAR path",
        &aar.aar,
    );
    path_row(&card, ctx, "bridge.open_folder", &aar.aar, false);
    box_.append(&card);
}

pub(super) fn ohos_card(ctx: &Ctx, box_: &gtk::Box, ohos: &BridgeOhos) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "bridge.ohos_title",
        "HarmonyOS NAPI",
        "HarmonyOS NAPI",
    )));
    kv(
        &card,
        ctx,
        "bridge.schema",
        "schema",
        "Schema",
        &ohos.schema,
    );
    kv(&card, ctx, "bridge.ohos_sdk", "SDK", "SDK", &ohos.sdk);
    kv(
        &card,
        ctx,
        "bridge.abi",
        "ABI",
        "ABIs",
        &ohos.abi.join(", "),
    );
    if !ohos.glue.trim().is_empty() {
        kv(
            &card,
            ctx,
            "bridge.ohos_glue",
            "NAPI 胶水",
            "NAPI glue",
            &ohos.glue,
        );
        path_row(&card, ctx, "bridge.open_folder", &ohos.glue, false);
    }
    if !ohos.modules.is_empty() {
        card.append(&widgets::section(&ctx.t_or(
            "bridge.ohos_modules",
            "模块",
            "Modules",
        )));
        for module in &ohos.modules {
            path_row(&card, ctx, "bridge.open_folder", module, false);
        }
    }
    box_.append(&card);
}

pub(super) fn wasm_card(ctx: &Ctx, box_: &gtk::Box, wasm: &BridgeWasm) {
    let card = card_box();
    card.append(&widgets::title(&ctx.t_or(
        "bridge.wasm_title",
        "wasm 出口",
        "wasm output",
    )));
    kv(
        &card,
        ctx,
        "bridge.schema",
        "schema",
        "Schema",
        &wasm.schema,
    );
    kv(
        &card,
        ctx,
        "bridge.sandbox",
        "sandbox",
        "sandbox",
        &wasm.sandbox,
    );
    let cached = if wasm.cached {
        ctx.t_or("bridge.cached_hit", "是（缓存命中）", "Yes (cache hit)")
    } else {
        ctx.t_or("bridge.cached_miss", "否（新构建）", "No (fresh build)")
    };
    kv(
        &card,
        ctx,
        "bridge.cached",
        "缓存命中",
        "Cache hit",
        &cached,
    );
    kv(
        &card,
        ctx,
        "bridge.cache_key",
        "缓存键",
        "Cache key",
        wasm.key.as_deref().unwrap_or(""),
    );
    if let Some(functions) = wasm.functions {
        kv(
            &card,
            ctx,
            "bridge.functions",
            "导出函数数",
            "Exported functions",
            &functions.to_string(),
        );
    }
    if let Some(size) = &wasm.size {
        kv(
            &card,
            ctx,
            "bridge.wasm_bytes",
            "wasm 大小",
            "wasm size",
            &widgets::format_bytes(size.wasm_bytes),
        );
        let opt = &size.wasm_opt;
        let applied = if opt.applied {
            ctx.t_or("bridge.wasm_opt_applied", "已应用", "Applied")
        } else {
            ctx.t_or("bridge.wasm_opt_skipped", "未应用", "Not applied")
        };
        kv(
            &card,
            ctx,
            "bridge.wasm_opt",
            "wasm-opt",
            "wasm-opt",
            &applied,
        );
        if let Some(tool) = &opt.tool {
            kv(
                &card,
                ctx,
                "bridge.wasm_opt_tool",
                "wasm-opt 工具",
                "wasm-opt tool",
                tool,
            );
        }
        kv(
            &card,
            ctx,
            "bridge.wasm_opt_args",
            "wasm-opt 参数",
            "wasm-opt args",
            &opt.args,
        );
        if opt.before > 0 || opt.after > 0 {
            let delta = format!(
                "{} → {}",
                widgets::format_bytes(opt.before),
                widgets::format_bytes(opt.after)
            );
            kv(
                &card,
                ctx,
                "bridge.wasm_opt_size",
                "裁剪前后",
                "Before → after",
                &delta,
            );
        }
        if let Some(note) = &opt.note {
            kv(&card, ctx, "bridge.wasm_opt_note", "说明", "Note", note);
        }
    }
    if !wasm.dir.trim().is_empty() {
        card.append(&widgets::section(&ctx.t_or(
            "bridge.wasm_dir",
            "输出目录",
            "Output dir",
        )));
        path_row(&card, ctx, "bridge.open_folder", &wasm.dir, true);
        if !wasm.files.is_empty() {
            card.append(&widgets::section(&ctx.t_or(
                "bridge.wasm_files",
                "文件",
                "Files",
            )));
            for file in &wasm.files {
                path_row(
                    &card,
                    ctx,
                    "bridge.open_folder",
                    &join_path(&wasm.dir, file),
                    false,
                );
            }
        }
    }
    box_.append(&card);
}

pub(crate) fn render(ctx: &Ctx, box_: &gtk::Box, outcome: &BridgeOutcome) {
    let finished = &outcome.finished;
    if finished.cancelled {
        box_.append(&widgets::dim(&ctx.t_or(
            "bridge.cancelled",
            "已取消。",
            "Cancelled.",
        )));
        return;
    }
    let events = &finished.events;
    if let Some(failure) = &finished.failure {
        append_failure(ctx, box_, failure, &finished.stderr, &events.warnings);
        return;
    }
    match outcome.tab {
        BridgeTab::Generate => {
            let mut shown = false;
            if let Some(plan) = &events.plan {
                plan_card(ctx, box_, plan);
                shown = true;
            }
            if let Some(generated) = &events.generated {
                generated_card(ctx, box_, generated);
                shown = true;
            }
            if !shown {
                missing_event(ctx, box_, "bridge-plan / bridge-generated");
            }
        }
        BridgeTab::Aar => match &events.aar {
            Some(aar) => aar_card(ctx, box_, aar),
            None => missing_event(ctx, box_, "bridge-aar"),
        },
        BridgeTab::Ohos => match &events.ohos {
            Some(ohos) => ohos_card(ctx, box_, ohos),
            None => missing_event(ctx, box_, "bridge-ohos"),
        },
        BridgeTab::Wasm => match &events.wasm {
            Some(wasm) => wasm_card(ctx, box_, wasm),
            None => missing_event(ctx, box_, "bridge-wasm"),
        },
    }
    append_warnings(ctx, box_, &events.warnings);
}
