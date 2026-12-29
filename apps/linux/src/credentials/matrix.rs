//! 签名支持矩阵（静态、老实映射 CLI DAG 现状，来源：设计文档 §5.4）。

use super::TARGET_SIGNING;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainState {
    Integrated,
    ReleaseGpg,
    PackagingLeg,
    PlatformTool,
    NotIntegrated,
    NoSigning,
}

impl ChainState {
    pub fn label(self, lang: &str) -> &'static str {
        let zh = lang == "zh";
        match self {
            Self::Integrated => {
                if zh {
                    "CLI DAG 已接入"
                } else {
                    "Integrated in CLI DAG"
                }
            }
            Self::ReleaseGpg => {
                if zh {
                    "release 仓库 GPG 签名"
                } else {
                    "Release repository GPG signing"
                }
            }
            Self::PackagingLeg => {
                if zh {
                    "打包腿内 pkg_sign"
                } else {
                    "Packaging-leg pkg_sign"
                }
            }
            Self::PlatformTool => {
                if zh {
                    "平台侧签名工具"
                } else {
                    "Platform signing tool"
                }
            }
            Self::NotIntegrated => {
                if zh {
                    "桌面签名链未接入"
                } else {
                    "Desktop signing chain not integrated"
                }
            }
            Self::NoSigning => {
                if zh {
                    "无须签名"
                } else {
                    "No signing required"
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixRow {
    pub target: &'static str,
    pub profile: Option<&'static str>,
    pub state: ChainState,
}

impl MatrixRow {
    pub fn note(&self, lang: &str) -> String {
        note_for(self.target, self.profile, lang)
    }
}

pub fn state_for(target: &str, profile: Option<&str>) -> ChainState {
    if profile.is_none() {
        return ChainState::NoSigning;
    }
    match target {
        "windows" | "macos" => ChainState::NotIntegrated,
        "linux" | "ubuntu" | "fedora" | "mint" | "freebsd" | "netbsd" => ChainState::ReleaseGpg,
        "openbsd" => ChainState::PackagingLeg,
        "tizen-tv" => ChainState::PlatformTool,
        "android" | "android-tv" | "fire-tv" | "grapheneos" | "android-automotive" | "wearos"
        | "ios" | "tvos" | "watchos" | "harmonyos" | "harmonyos-tv" => ChainState::Integrated,
        _ => ChainState::NotIntegrated,
    }
}

pub fn note_for(target: &str, profile: Option<&str>, lang: &str) -> String {
    let zh = lang == "zh";
    if profile.is_none() {
        if matches!(target, "web" | "chromeos-pwa") {
            return if zh {
                "无内建签名，SRI 清单".to_string()
            } else {
                "No built-in signing; SRI manifest".to_string()
            };
        }
        return if zh {
            "无须签名".to_string()
        } else {
            "No signing required".to_string()
        };
    }
    match target {
        "windows" => {
            if zh {
                "msi：桌面签名链未接入".to_string()
            } else {
                "msi: desktop signing chain not integrated".to_string()
            }
        }
        "macos" => {
            if zh {
                "dmg：桌面签名链未接入".to_string()
            } else {
                "dmg: desktop signing chain not integrated".to_string()
            }
        }
        "ios" | "tvos" => {
            if zh {
                "ipa + codesign（macOS 公证在 CLI DAG 之外，见下方指引）".to_string()
            } else {
                "ipa + codesign (macOS notarization outside CLI DAG; see guidance)".to_string()
            }
        }
        "watchos" => "watch + codesign".to_string(),
        "harmonyos" | "harmonyos-tv" => "hap + hap-sign-tool".to_string(),
        "android" | "android-tv" | "fire-tv" | "grapheneos" | "android-automotive" | "wearos" => {
            if zh {
                "apk/aab 内置签名与校验".to_string()
            } else {
                "apk/aab built-in signing and verification".to_string()
            }
        }
        "linux" | "ubuntu" | "fedora" | "mint" | "freebsd" | "netbsd" => {
            if zh {
                "apt/rpm/pacman/pkg 仓库走 release 仓库 GPG 签名".to_string()
            } else {
                "apt/rpm/pacman/pkg repositories signed via release GPG".to_string()
            }
        }
        "openbsd" => {
            if zh {
                "打包腿内 pkg_sign（POLYPACK_OPENBSD_SIGNIFY_KEY）".to_string()
            } else {
                "Packaging-leg pkg_sign (POLYPACK_OPENBSD_SIGNIFY_KEY)".to_string()
            }
        }
        "tizen-tv" => {
            if zh {
                "wgt 使用平台侧签名工具".to_string()
            } else {
                "wgt signed with platform-side tool".to_string()
            }
        }
        _ => ChainState::for_target_fallback(lang),
    }
}

impl ChainState {
    fn for_target_fallback(lang: &str) -> String {
        Self::NoSigning.label(lang).to_string()
    }
}

pub fn support_matrix() -> Vec<MatrixRow> {
    TARGET_SIGNING
        .iter()
        .map(|(target, profile)| MatrixRow {
            target,
            profile: *profile,
            state: state_for(target, *profile),
        })
        .collect()
}
