//! 快捷键唯一真源：加速键注册与「快捷键速查」共用同一张表。

use crate::ui::{Ctx, widgets};

/// 一条已实现的快捷键：GTK accel、展示文案、窗口动作名（不含 `win.` 前缀）与中英文说明。
pub struct Shortcut {
    pub accel: &'static str,
    pub display: &'static str,
    pub action: &'static str,
    pub key: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
}

/// 实际注册到窗口的全部动作名（`wire_actions` 必须与之一致）。
pub const WINDOW_ACTIONS: [&str; 16] = [
    "palette",
    "settings",
    "open-project",
    "open-config",
    "new-project",
    "build",
    "quit",
    "page-1",
    "page-2",
    "page-3",
    "page-4",
    "page-5",
    "page-6",
    "page-7",
    "page-8",
    "page-9",
];

/// 已实现的快捷键列表（速查对话框只展示这里列出的条目）。
pub const SHORTCUTS: &[Shortcut] = &[
    Shortcut {
        accel: "<Control>k",
        display: "Ctrl+K",
        action: "palette",
        key: "shortcuts.palette",
        zh: "命令面板",
        en: "Command palette",
    },
    Shortcut {
        accel: "<Control>comma",
        display: "Ctrl+,",
        action: "settings",
        key: "shortcuts.settings",
        zh: "设置",
        en: "Settings",
    },
    Shortcut {
        accel: "<Control>o",
        display: "Ctrl+O",
        action: "open-project",
        key: "shortcuts.open_project",
        zh: "打开项目",
        en: "Open project",
    },
    Shortcut {
        accel: "<Control><Shift>o",
        display: "Ctrl+Shift+O",
        action: "open-config",
        key: "shortcuts.open_config",
        zh: "打开配置文件",
        en: "Open config file",
    },
    Shortcut {
        accel: "<Control>n",
        display: "Ctrl+N",
        action: "new-project",
        key: "shortcuts.new_project",
        zh: "新建项目",
        en: "New project",
    },
    Shortcut {
        accel: "<Control>b",
        display: "Ctrl+B",
        action: "build",
        key: "shortcuts.build",
        zh: "前往构建页",
        en: "Go to Build",
    },
    Shortcut {
        accel: "<Control>q",
        display: "Ctrl+Q",
        action: "quit",
        key: "shortcuts.quit",
        zh: "退出",
        en: "Quit",
    },
    Shortcut {
        accel: "<Control>1",
        display: "Ctrl+1",
        action: "page-1",
        key: "shortcuts.page_1",
        zh: "首页",
        en: "Home",
    },
    Shortcut {
        accel: "<Control>2",
        display: "Ctrl+2",
        action: "page-2",
        key: "shortcuts.page_2",
        zh: "项目",
        en: "Project",
    },
    Shortcut {
        accel: "<Control>3",
        display: "Ctrl+3",
        action: "page-3",
        key: "shortcuts.page_3",
        zh: "构建",
        en: "Build",
    },
    Shortcut {
        accel: "<Control>4",
        display: "Ctrl+4",
        action: "page-4",
        key: "shortcuts.page_4",
        zh: "校验与 SBOM",
        en: "Verify & SBOM",
    },
    Shortcut {
        accel: "<Control>5",
        display: "Ctrl+5",
        action: "page-5",
        key: "shortcuts.page_5",
        zh: "桥接",
        en: "Bridge",
    },
    Shortcut {
        accel: "<Control>6",
        display: "Ctrl+6",
        action: "page-6",
        key: "shortcuts.page_6",
        zh: "签名与凭据",
        en: "Signing & Credentials",
    },
    Shortcut {
        accel: "<Control>7",
        display: "Ctrl+7",
        action: "page-7",
        key: "shortcuts.page_7",
        zh: "商店提审",
        en: "Store Publish",
    },
    Shortcut {
        accel: "<Control>8",
        display: "Ctrl+8",
        action: "page-8",
        key: "shortcuts.page_8",
        zh: "仓库与 OTA",
        en: "Repository & OTA",
    },
    Shortcut {
        accel: "<Control>9",
        display: "Ctrl+9",
        action: "page-9",
        key: "shortcuts.page_9",
        zh: "部署（LINE LIFF）",
        en: "Deploy (LINE LIFF)",
    },
];

/// 弹窗展示当前语言下的快捷键速查。
pub fn show_cheatsheet(ctx: &Ctx) {
    let heading = ctx.t_or("shortcuts.title", "快捷键速查", "Keyboard shortcuts");
    let body = SHORTCUTS
        .iter()
        .map(|item| format!("{}\t{}", item.display, ctx.t_or(item.key, item.zh, item.en)))
        .collect::<Vec<_>>()
        .join("\n");
    let close = ctx.tr("common.close");
    widgets::message(&ctx.window, &heading, &body, &close);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_shortcut_has_registered_action_unique_accel_and_text() {
        let mut accels = BTreeSet::new();
        for item in SHORTCUTS {
            assert!(
                WINDOW_ACTIONS.contains(&item.action),
                "未注册的动作：{}",
                item.action
            );
            assert!(accels.insert(item.accel), "重复加速键：{}", item.accel);
            assert!(item.accel.starts_with("<Control>"));
            assert!(!item.display.trim().is_empty());
            assert!(!item.zh.trim().is_empty() && !item.en.trim().is_empty());
        }
    }

    #[test]
    fn every_window_action_has_a_shortcut() {
        for action in WINDOW_ACTIONS {
            assert!(
                SHORTCUTS.iter().any(|item| item.action == action),
                "动作 {action} 缺少快捷键条目"
            );
        }
    }
}
