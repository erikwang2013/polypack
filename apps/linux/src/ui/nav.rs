//! 侧栏页面顺序与文案键。

/// 侧栏页面顺序与文案键（工具箱位于农场之后、历史之前）。
pub const NAV_ITEMS: [(&str, &str); 15] = [
    ("home", "nav.home"),
    ("project", "nav.project"),
    ("build", "nav.build"),
    ("verify", "nav.verify"),
    ("bridge", "nav.bridge"),
    ("signing", "nav.signing"),
    ("publish", "nav.publish"),
    ("release", "nav.release"),
    ("deploy", "nav.deploy"),
    ("plugins", "nav.plugins"),
    ("targets", "nav.targets"),
    ("farm", "nav.farm"),
    ("toolbox", "nav.toolbox"),
    ("history", "nav.history"),
    ("settings", "nav.settings"),
];

/// 侧栏分组标题（文案键、中英回退）与该组包含的页面数，顺序与 [`NAV_ITEMS`] 一致。
pub const NAV_GROUPS: [(&str, &str, &str, usize); 7] = [
    ("nav.group_workspace", "工作台", "Workspace", 2),
    ("nav.group_build", "构建", "Build", 3),
    ("nav.group_signing", "签名", "Signing", 1),
    ("nav.group_publish", "发布", "Publish", 3),
    ("nav.group_extend", "扩展", "Extend", 4),
    ("nav.group_history", "记录", "History", 1),
    ("nav.group_settings", "设置", "Settings", 1),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_groups_cover_all_items_in_order() {
        let total: usize = NAV_GROUPS.iter().map(|(_, _, _, count)| count).sum();
        assert_eq!(total, NAV_ITEMS.len());
        for (key, zh, en, count) in NAV_GROUPS {
            assert!(count > 0, "{key} 分组不能为空");
            assert!(!zh.trim().is_empty() && !en.trim().is_empty());
            assert!(key.starts_with("nav.group_"));
        }
    }
}
