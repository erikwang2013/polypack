//! PolyPack Linux 原生客户端服务层与 UI。
//!
//! 服务层不依赖显示服务器，可在 `cargo test` 中直接测试；GTK 只在 [`ui`] 与 `main` 中初始化。

pub mod applog;
pub mod bridge;
pub mod build_plan;
pub mod build_state;
pub mod cancel;
pub mod credentials;
pub mod deploy;
pub mod digest;
pub mod doctor;
pub mod error_codes;
pub mod farm;
pub mod fsutil;
pub mod history;
pub mod home;
pub mod i18n;
pub mod new_project;
pub mod onboarding;
pub mod plugins;
pub mod project;
pub mod project_edit;
pub mod publish;
pub mod release;
pub mod retry;
pub mod settings;
pub mod sidecar;
pub mod targets;
pub mod toolbox;
pub mod ui;
pub mod verify;
pub mod workspace;
