//! 设置页「通知与更新」与关于链接：按安装形态给出诚实的更新指引，不伪造下载 / 安装能力。

/// 仓库地址（与根 `Cargo.toml` 的 `repository` 及 git remote 一致）。
pub const REPO_URL: &str = "https://github.com/erikwang2013/polypack";
/// 发布页地址（查看新版本与产物）。
pub const RELEASES_URL: &str = "https://github.com/erikwang2013/polypack/releases";

/// 关于 / 文档链接项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocLink {
    pub key: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
    pub url: &'static str,
}

/// 仓库中确实存在的文档链接（README / INSTALL / GUI / OTA / 许可 / 问题反馈）。
pub const DOCS_LINKS: &[DocLink] = &[
    DocLink {
        key: "about.docs_readme",
        zh: "README",
        en: "README",
        url: "https://github.com/erikwang2013/polypack/blob/main/README.md",
    },
    DocLink {
        key: "about.docs_install",
        zh: "安装指南",
        en: "Install guide",
        url: "https://github.com/erikwang2013/polypack/blob/main/docs/INSTALL.md",
    },
    DocLink {
        key: "about.docs_gui",
        zh: "桌面客户端文档",
        en: "Desktop app guide",
        url: "https://github.com/erikwang2013/polypack/blob/main/docs/GUI.md",
    },
    DocLink {
        key: "about.docs_ota",
        zh: "OTA 更新清单文档",
        en: "OTA manifest docs",
        url: "https://github.com/erikwang2013/polypack/blob/main/docs/OTA.md",
    },
    DocLink {
        key: "about.license",
        zh: "许可协议",
        en: "License",
        url: "https://github.com/erikwang2013/polypack/blob/main/LICENSE",
    },
    DocLink {
        key: "about.issues",
        zh: "问题反馈",
        en: "Report an issue",
        url: "https://github.com/erikwang2013/polypack/issues",
    },
];

/// 应用更新与发布页「OTA 更新清单」的区分说明。
pub const OTA_DISTINCTION_ZH: &str = "注意：这里的「应用更新」指桌面客户端本身；发布页上的「OTA 更新清单」是给已安装业务应用推送更新的签名清单，两者不是同一件事。";
pub const OTA_DISTINCTION_EN: &str = "Note: \"App update\" here means this desktop client itself; the \"OTA update manifest\" on the releases page is a signed manifest for pushing updates to installed apps — they are unrelated.";

/// 当前运行的安装形态（仅凭 APPIMAGE 环境变量诚实推断）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallForm {
    AppImage,
    PackageManager,
}

/// 更新指引（按语言给出标题 / 说明 / 可复制命令）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateGuidance {
    pub form: InstallForm,
    pub zh_title: &'static str,
    pub en_title: &'static str,
    pub zh_detail: &'static str,
    pub en_detail: &'static str,
    pub commands: &'static [&'static str],
}

pub const APT_COMMAND: &str = "sudo apt update && sudo apt install --only-upgrade polypack";
pub const DNF_COMMAND: &str = "sudo dnf upgrade polypack";

/// 检测安装形态：`APPIMAGE` 非空即视为 AppImage 运行；否则按发行版包管理器处理。
pub fn detect_install_form(appimage_env: Option<&str>) -> InstallForm {
    match appimage_env {
        Some(value) if !value.trim().is_empty() => InstallForm::AppImage,
        _ => InstallForm::PackageManager,
    }
}

/// 按安装形态映射更新指引。
pub fn update_guidance(appimage_env: Option<&str>) -> UpdateGuidance {
    match detect_install_form(appimage_env) {
        InstallForm::AppImage => UpdateGuidance {
            form: InstallForm::AppImage,
            zh_title: "AppImage 需手动更新",
            en_title: "AppImage updates are manual",
            zh_detail: "当前以 AppImage 运行：从发布页下载新版本并替换 AppImage 文件；应用不会自动覆写当前文件。",
            en_detail: "Running as an AppImage: download the new version from the releases page and replace the AppImage file; the app never overwrites itself.",
            commands: &[],
        },
        InstallForm::PackageManager => UpdateGuidance {
            form: InstallForm::PackageManager,
            zh_title: "由 APT / DNF 软件源升级",
            en_title: "Upgrade via APT / DNF",
            zh_detail: "按你的发行版包管理器执行（Debian / Ubuntu 用 APT，Fedora / RHEL 用 DNF）；应用自身不会修改系统软件包。",
            en_detail: "Run the command for your distribution's package manager (APT on Debian/Ubuntu, DNF on Fedora/RHEL); the app never modifies system packages.",
            commands: &[APT_COMMAND, DNF_COMMAND],
        },
    }
}
