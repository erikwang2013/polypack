//! 桥接页：`bridge generate / aar / ohos / wasm` 四个子任务的表单、流式运行与产物卡片。
//!
//! 工具探测只展示 doctor 真实预检项（NDK / OHOS SDK）；未预检工具如实标注为运行时探测，
//! 缺失不产假产物。命令均为本地代码生成 / 交叉编译，需要已打开工程的 `polypack.toml`。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::gtk;
use adw::prelude::*;
use libadwaita as adw;

use crate::bridge::{BridgeFinished, ToolProbe, doctor_probe};
use crate::ui::plugins::RunSlot;
use crate::ui::{AppState, Ctx, widgets};

mod cards;
mod cards_targets;
mod form;
mod run;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BridgeTab {
    Generate,
    Aar,
    Ohos,
    Wasm,
}

#[derive(Clone)]
pub(crate) struct BridgeOutcome {
    pub(crate) tab: BridgeTab,
    pub(crate) finished: BridgeFinished,
}

#[derive(Default)]
pub(crate) struct BridgeState {
    /// 当前运行中的子命令（用于状态文案）。
    pub(crate) tab: Option<BridgeTab>,
    pub(crate) error: Option<String>,
    pub(crate) result: Option<BridgeOutcome>,
    pub(crate) last_config: Option<PathBuf>,
}

pub(crate) struct BridgePage {
    pub(crate) generate: form::GenerateTab,
    pub(crate) aar: form::AarTab,
    pub(crate) ohos: form::OhosTab,
    pub(crate) wasm: form::WasmTab,
    pub(crate) no_project: gtk::Label,
    pub(crate) config_label: gtk::Label,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) status_label: gtk::Label,
    pub(crate) error_label: gtk::Label,
    pub(crate) output_box: gtk::Box,
}

pub(crate) struct BridgeShared {
    pub(crate) ctx: Ctx,
    pub(crate) page: BridgePage,
    pub(crate) state: Rc<RefCell<BridgeState>>,
    pub(crate) running: Rc<RefCell<RunSlot>>,
}

pub(crate) fn build(ctx: &Ctx) -> gtk::Widget {
    let root = widgets::vbox(10);
    root.set_margin_top(18);
    root.set_margin_bottom(24);
    root.set_margin_start(24);
    root.set_margin_end(24);
    root.set_hexpand(true);
    root.set_vexpand(true);

    let heading = widgets::heading("");
    ctx.bind_text_or(&heading, "bridge.title", "桥接", "Bridge");
    root.append(&heading);
    let intro = widgets::dim("");
    ctx.bind_text_or(
        &intro,
        "bridge.intro",
        "生成 Kotlin / Swift / napi 绑定、Android AAR、HarmonyOS NAPI 模块与 wasm 出口；工具缺失会如实告警或报错，不产假产物。",
        "Generate Kotlin / Swift / napi bindings, Android AAR, HarmonyOS NAPI modules and wasm output; missing tools are reported honestly and never produce fake artifacts.",
    );
    root.append(&intro);

    let no_project = widgets::error_label("");
    ctx.bind_text_or(
        &no_project,
        "bridge.no_project",
        "请先打开工程：桥接命令需要工程的 polypack.toml 作为 --config。",
        "Open a project first: bridge commands need the project's polypack.toml as --config.",
    );
    root.append(&no_project);
    let config_label = widgets::dim("");
    root.append(&config_label);

    let tabs = widgets::hbox(0);
    tabs.add_css_class("linked");
    let tab_gen = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(
        &tab_gen,
        "bridge.tab_generate",
        "生成绑定",
        "Generate bindings",
    );
    let tab_aar = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(&tab_aar, "bridge.tab_aar", "Android AAR", "Android AAR");
    let tab_ohos = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(
        &tab_ohos,
        "bridge.tab_ohos",
        "HarmonyOS NAPI",
        "HarmonyOS NAPI",
    );
    let tab_wasm = gtk::ToggleButton::with_label("");
    ctx.bind_text_or(&tab_wasm, "bridge.tab_wasm", "wasm 出口", "wasm output");
    tab_aar.set_group(Some(&tab_gen));
    tab_ohos.set_group(Some(&tab_gen));
    tab_wasm.set_group(Some(&tab_gen));
    tab_gen.set_active(true);
    tabs.append(&tab_gen);
    tabs.append(&tab_aar);
    tabs.append(&tab_ohos);
    tabs.append(&tab_wasm);
    root.append(&tabs);

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vhomogeneous(false);
    let (gen_widget, generate) = form::build_generate(ctx);
    let (aar_widget, aar) = form::build_aar(ctx);
    let (ohos_widget, ohos) = form::build_ohos(ctx);
    let (wasm_widget, wasm) = form::build_wasm(ctx);
    stack.add_named(&gen_widget, Some("generate"));
    stack.add_named(&aar_widget, Some("aar"));
    stack.add_named(&ohos_widget, Some("ohos"));
    stack.add_named(&wasm_widget, Some("wasm"));
    for (tab, name) in [
        (&tab_gen, "generate"),
        (&tab_aar, "aar"),
        (&tab_ohos, "ohos"),
        (&tab_wasm, "wasm"),
    ] {
        let stack = stack.clone();
        tab.connect_toggled(move |btn| {
            if btn.is_active() {
                stack.set_visible_child_name(name);
            }
        });
    }
    root.append(&stack);

    let actions = widgets::hbox(8);
    let cancel_btn = gtk::Button::with_label("");
    ctx.bind_text(&cancel_btn, "common.cancel");
    cancel_btn.set_sensitive(false);
    actions.append(&cancel_btn);
    root.append(&actions);

    let status_label = widgets::dim("");
    root.append(&status_label);
    let error_label = widgets::error_label("");
    error_label.set_visible(false);
    root.append(&error_label);
    let output_box = widgets::vbox(8);
    root.append(&output_box);

    let shared = Rc::new(BridgeShared {
        ctx: ctx.clone(),
        page: BridgePage {
            generate,
            aar,
            ohos,
            wasm,
            no_project,
            config_label,
            cancel_btn,
            status_label,
            error_label,
            output_box,
        },
        state: Rc::new(RefCell::new(BridgeState::default())),
        running: Rc::new(RefCell::new(RunSlot::default())),
    });
    form::wire(&shared);
    {
        let shared = shared.clone();
        ctx.register(move |state| refresh(&shared, state));
    }
    widgets::scrolled(&root, true).upcast()
}

fn probe_line(state: &AppState, probe_id: &str, name: &str, fix_zh: &str, fix_en: &str) -> String {
    match doctor_probe(state.doctor.as_ref(), probe_id) {
        ToolProbe::Ready { path, version } => {
            let detail = if version.trim().is_empty() {
                path
            } else {
                format!("{version}（{path}）")
            };
            state.t_or(
                "bridge.tool_ready",
                &format!("{name}：doctor 已检测到 {detail}"),
                &format!("{name}: doctor detected {detail}"),
            )
        }
        ToolProbe::Missing { note } => {
            let detail = note
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(|text| format!("（{text}）"))
                .unwrap_or_default();
            let fix = state.t_or("bridge.tool_fix", fix_zh, fix_en);
            state.t_or(
                "bridge.tool_missing",
                &format!("{name}：doctor 未检测到{detail}；{fix}运行时会如实告警或报错，不产假产物。"),
                &format!("{name}: doctor reports missing{detail}; {fix} Runtime reports it honestly and never produces fake artifacts."),
            )
        }
        ToolProbe::Unprobed => state.t_or(
            "bridge.tool_unprobed",
            &format!("{name}：doctor 未预检；运行时由 CLI 探测。"),
            &format!("{name}: not pre-probed by doctor; probed by the CLI at runtime."),
        ),
    }
}

fn refresh(shared: &Rc<BridgeShared>, state: &AppState) {
    let ctx = &shared.ctx;
    let page = &shared.page;
    let config = state
        .project
        .as_ref()
        .map(|project| project.config_path.clone());
    let has_project = config.is_some();
    let running = shared.running.borrow().active;
    let cancelling = shared.running.borrow().cancelling;
    let stale = {
        let st = shared.state.borrow();
        st.last_config != config
    };
    if !running && stale {
        let mut st = shared.state.borrow_mut();
        st.result = None;
        st.error = None;
        st.last_config = config.clone();
    }
    page.no_project.set_visible(!has_project);
    let config_text = match &config {
        Some(path) => state.t_or(
            "bridge.config",
            &format!("工程配置（--config）：{}", path.display()),
            &format!("Project config (--config): {}", path.display()),
        ),
        None => state.t_or(
            "bridge.config_none",
            "工程配置（--config）：未打开工程",
            "Project config (--config): no project open",
        ),
    };
    page.config_label.set_text(&config_text);
    let idle = !running;
    page.generate.btn.set_sensitive(has_project && idle);
    page.aar.btn.set_sensitive(has_project && idle);
    page.ohos.btn.set_sensitive(has_project && idle);
    page.wasm.btn.set_sensitive(has_project && idle);
    page.cancel_btn.set_sensitive(running && !cancelling);

    let (tab, error) = {
        let st = shared.state.borrow();
        (st.tab, st.error.clone())
    };
    let status = if running {
        let busy = match tab {
            Some(BridgeTab::Generate) => state.t_or(
                "bridge.running_generate",
                "正在运行 bridge generate…",
                "Running bridge generate…",
            ),
            Some(BridgeTab::Aar) => state.t_or(
                "bridge.running_aar",
                "正在运行 bridge aar…",
                "Running bridge aar…",
            ),
            Some(BridgeTab::Ohos) => state.t_or(
                "bridge.running_ohos",
                "正在运行 bridge ohos…",
                "Running bridge ohos…",
            ),
            Some(BridgeTab::Wasm) => state.t_or(
                "bridge.running_wasm",
                "正在运行 bridge wasm…",
                "Running bridge wasm…",
            ),
            None => state.t_or("bridge.running", "正在运行…", "Running…"),
        };
        if cancelling {
            format!(
                "{busy} {}",
                state.t_or("bridge.cancelling", "正在取消…", "Cancelling…")
            )
        } else {
            busy
        }
    } else {
        state.t_or(
            "bridge.idle",
            "就绪：桥接命令只读写工程本地产物；缺失工具会如实告警或报错，不产假产物。",
            "Ready: bridge commands touch only local project artifacts; missing tools are reported honestly and never produce fake artifacts.",
        )
    };
    page.status_label.set_text(&status);
    match &error {
        Some(err) => {
            page.error_label
                .set_text(&crate::ui::diagnostics::scrub_state(state, err));
            page.error_label.set_visible(true);
        }
        None => {
            page.error_label.set_text("");
            page.error_label.set_visible(false);
        }
    }

    // 工具探测状态（只报告 doctor 真实预检 + 如实标注未预检项）
    let ndk = state.t_or("bridge.tool_ndk", "Android NDK", "Android NDK");
    let ndk_line = probe_line(
        state,
        "android-ndk",
        &ndk,
        "在设置页填写 ANDROID_NDK_HOME 或安装 NDK 后点「重新检测」；",
        "Set ANDROID_NDK_HOME in Settings or install the NDK, then re-check; ",
    );
    let kotlinc = state.t_or(
        "bridge.tool_kotlinc",
        "kotlinc / JNA（仅勾选 --kotlin 时需要）：未纳入 doctor 预检；CLI 运行时探测 kotlinc 与 JNA（$POLYPACK_JNA_JAR、同目录或 ~/.cache/polypack/tools/kotlin/），缺失会如实告警并跳过 classes.jar。",
        "kotlinc / JNA (needed only with --kotlin): not pre-probed by doctor; the CLI probes kotlinc and JNA at runtime ($POLYPACK_JNA_JAR, same dir or ~/.cache/polypack/tools/kotlin/) and warns honestly, skipping classes.jar when missing.",
    );
    page.aar.tools.set_text(&format!("{ndk_line}\n{kotlinc}"));

    let ohos = state.t_or("bridge.tool_ohos", "HarmonyOS SDK", "HarmonyOS SDK");
    let ohos_line = probe_line(
        state,
        "harmonyos-sdk",
        &ohos,
        "在设置页填写 HARMONYOS_TOOLS 或设置 POLYPACK_OHOS_SDK / DEVECO_SDK_HOME / OHOS_SDK_HOME 后点「重新检测」；",
        "Set HARMONYOS_TOOLS in Settings or set POLYPACK_OHOS_SDK / DEVECO_SDK_HOME / OHOS_SDK_HOME, then re-check; ",
    );
    page.ohos.tools.set_text(&ohos_line);

    let uniffi = state.t_or(
        "bridge.tool_uniffi",
        "uniffi-bindgen：未纳入 doctor 预检；CLI 运行时按 $POLYPACK_UNIFFI_BINDGEN → PATH → cargo 回退探测，缺失会报 E_BRIDGE_0001 且不产假产物。修复：设置 POLYPACK_UNIFFI_BINDGEN 或把 uniffi-bindgen 放进 PATH。",
        "uniffi-bindgen: not pre-probed by doctor; the CLI probes $POLYPACK_UNIFFI_BINDGEN → PATH → cargo fallback at runtime and fails with E_BRIDGE_0001 without fake artifacts when missing. Fix: set POLYPACK_UNIFFI_BINDGEN or put uniffi-bindgen on PATH.",
    );
    page.generate.tools.set_text(&uniffi);

    let wasm_bindgen = state.t_or(
        "bridge.tool_wasm_bindgen",
        "wasm-bindgen（0.2.129）：未纳入 doctor 预检；CLI 运行时按 $POLYPACK_WASM_BINDGEN → PATH → ~/.cache/polypack/tools/wasm-bindgen 探测，缺失会报 E_BRIDGE_0001 且不产假产物。修复：设置 POLYPACK_WASM_BINDGEN 或安装 wasm-bindgen 0.2.129。",
        "wasm-bindgen (0.2.129): not pre-probed by doctor; the CLI probes $POLYPACK_WASM_BINDGEN → PATH → ~/.cache/polypack/tools/wasm-bindgen at runtime and fails with E_BRIDGE_0001 without fake artifacts when missing. Fix: set POLYPACK_WASM_BINDGEN or install wasm-bindgen 0.2.129.",
    );
    let wasm_opt = state.t_or(
        "bridge.tool_wasm_opt",
        "wasm-opt（可选）：未纳入 doctor 预检；CLI 运行时按 $POLYPACK_WASM_OPT → PATH → 工具缓存探测，缺失时不做体积裁剪并如实标注 size.wasm_opt.applied=false。",
        "wasm-opt (optional): not pre-probed by doctor; the CLI probes $POLYPACK_WASM_OPT → PATH → tools cache at runtime; when missing it skips size trimming and reports size.wasm_opt.applied=false honestly.",
    );
    page.wasm
        .tools
        .set_text(&format!("{wasm_bindgen}\n{wasm_opt}"));

    widgets::clear_box(&page.output_box);
    let result = shared.state.borrow().result.clone();
    if let Some(outcome) = &result {
        cards_targets::render(ctx, &page.output_box, outcome);
    }
}
